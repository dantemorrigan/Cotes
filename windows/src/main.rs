#![cfg_attr(windows, windows_subsystem = "windows")]
#[macro_use]
mod lang;
#[cfg(windows)]
mod google;
#[cfg(any(windows, test))]
mod markdown;
mod model;
#[cfg(any(windows, test))]
mod oauth;
#[cfg(any(windows, test))]
mod session;
#[cfg(any(windows, test))]
mod sign_in_page;
#[cfg(any(windows, test))]
mod sort;
#[cfg(windows)]
mod sound;
#[cfg(any(windows, test))]
mod storage;
mod sync;
#[cfg(windows)]
mod tray;
#[cfg(windows)]
mod ui;

// RTSS reads this exported DWORD before attaching its in-app overlay.
// Keep the opt-out local to this executable, including portable copies.
#[cfg(windows)]
#[used]
#[unsafe(export_name = "RTSSHooksCompatibility")]
pub static RTSS_HOOKS_COMPATIBILITY: u32 = 0;

#[cfg(windows)]
fn main() {
    lang::init();
    if let Err(e) = ui::run() {
        rfd::MessageDialog::new()
            .set_title("Cotes")
            .set_description(lang::error(&e))
            .show();
    }
}
#[cfg(not(windows))]
fn main() {
    eprintln!("Cotes requires Windows 10/11")
}
