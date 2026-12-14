//! Native Windows setup dialogs. Passwords and recovery words never enter
//! the webview. Resource and control numbers are defined in setup.rc.
use crate::payment_auth::Remember;
use std::{cell::RefCell, ptr};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    System::LibraryLoader::GetModuleHandleW,
    UI::WindowsAndMessaging::{
        DialogBoxParamW, EndDialog, GetDlgItem, GetDlgItemTextW, GetWindowTextLengthW, IDCANCEL,
        IDOK, SetDlgItemTextW, SetWindowTextW, WM_CLOSE, WM_COMMAND, WM_INITDIALOG,
    },
};

#[derive(Clone, Copy, PartialEq)]
#[repr(usize)]
pub enum Kind {
    Input = 201,
    Backup = 202,
    Payment = 203,
    Confirm = 204,
}
const SESSION: i32 = 303;
const DEVICE: i32 = 304;
const ALWAYS_ASK: i32 = 305;
const DETAIL: i32 = 301;
const FIELD: i32 = 302;

struct Prompt {
    title: &'static str,
    detail: String,
    kind: Kind,
    answer: Option<(String, Remember)>,
}

// DialogBox runs a nested loop on the owning thread. Keep one prompt there
// and reject re-entry instead of passing pointers through window messages.
thread_local! {
    static ACTIVE: RefCell<Option<Prompt>> = const { RefCell::new(None) };
}

pub(crate) fn show(
    parent: HWND,
    title: &'static str,
    detail: String,
    kind: Kind,
) -> Option<(String, Remember)> {
    let resource = kind as usize;
    ACTIVE.with(|cell| {
        let mut active = cell.try_borrow_mut().ok()?;
        if active.is_some() {
            return None;
        }
        *active = Some(Prompt {
            title,
            detail,
            kind,
            answer: None,
        });
        Some(())
    })?;
    // SAFETY: parent is the wallet HWND on this thread. A low-word integer
    // resource ID is the Win32 MAKEINTRESOURCE representation.
    let result = unsafe {
        DialogBoxParamW(
            GetModuleHandleW(ptr::null()),
            resource as *const u16,
            parent,
            Some(dialog),
            0,
        )
    };
    let prompt = ACTIVE.take()?;
    if result != IDOK as isize {
        return None;
    }
    prompt.answer
}

// SAFETY (caller): hwnd is the open payment dialog.
unsafe fn choose(hwnd: HWND, id: i32) {
    use windows_sys::Win32::UI::Controls::CheckRadioButton;
    // SESSION..=ALWAYS_ASK are exactly the three choices (303, 304, 305).
    unsafe { CheckRadioButton(hwnd, SESSION, ALWAYS_ASK, id) };
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

unsafe extern "system" fn dialog(hwnd: HWND, message: u32, w: WPARAM, _: LPARAM) -> isize {
    ACTIVE.with(|cell| {
        let Ok(mut active) = cell.try_borrow_mut() else {
            return 0;
        };
        let Some(prompt) = active.as_mut() else {
            return 0;
        };
        // SAFETY: the dialog and child controls live for the callback. Strings
        // are terminated UTF-16 and all buffers outlive their synchronous calls.
        unsafe {
            match message {
                WM_INITDIALOG => {
                    let mut detail = wide(&prompt.detail);
                    let ok = SetWindowTextW(hwnd, wide(prompt.title).as_ptr()) != 0
                        && SetDlgItemTextW(hwnd, DETAIL, detail.as_ptr()) != 0;
                    detail.fill(0);
                    if prompt.kind == Kind::Payment {
                        choose(hwnd, ALWAYS_ASK);
                    }
                    if !ok {
                        EndDialog(hwnd, IDCANCEL as isize);
                    }
                }
                WM_COMMAND if w as u16 == IDOK as u16 => {
                    if prompt.kind == Kind::Backup {
                        prompt.answer = Some((String::new(), Remember::Never));
                    } else {
                        let len = GetWindowTextLengthW(GetDlgItem(hwnd, FIELD));
                        if !(1..=32767).contains(&len) {
                            return 1;
                        }
                        let mut buf = vec![0u16; len as usize + 1];
                        let count = GetDlgItemTextW(hwnd, FIELD, buf.as_mut_ptr(), len + 1);
                        if count == len as u32 {
                            use windows_sys::Win32::UI::Controls::IsDlgButtonChecked;
                            let remember = if matches!(prompt.kind, Kind::Payment | Kind::Confirm)
                                && IsDlgButtonChecked(hwnd, DEVICE) == 1
                            {
                                Remember::Device
                            } else if prompt.kind == Kind::Payment
                                && IsDlgButtonChecked(hwnd, SESSION) == 1
                            {
                                Remember::Session
                            } else {
                                Remember::Never
                            };
                            prompt.answer = String::from_utf16(&buf[..len as usize])
                                .ok()
                                .map(|s| (s, remember));
                        }
                        buf.fill(0);
                        SetDlgItemTextW(hwnd, FIELD, [0u16].as_ptr());
                    }
                    EndDialog(hwnd, IDOK as isize);
                }
                // The three remember choices are one group. Set it by hand:
                // the description text between them broke the automatic
                // grouping, so two choices could show as picked at once.
                WM_COMMAND
                    if prompt.kind == Kind::Payment
                        && matches!(w as u16 as i32, SESSION | DEVICE | ALWAYS_ASK) =>
                {
                    choose(hwnd, w as u16 as i32);
                }
                WM_CLOSE => {
                    EndDialog(hwnd, IDCANCEL as isize);
                }
                WM_COMMAND if w as u16 == IDCANCEL as u16 => {
                    EndDialog(hwnd, IDCANCEL as isize);
                }
                _ => return 0,
            }
        }
        1
    })
}
