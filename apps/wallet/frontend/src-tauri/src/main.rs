//! The desktop program. The whole app is the library (lib.rs), which the
//! iPhone app is built from too.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

fn main() {
    orien_wallet_lib::run();
}
