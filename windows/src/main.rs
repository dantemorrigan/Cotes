#![cfg_attr(windows, windows_subsystem = "windows")]
#[cfg(windows)]
mod google;
mod model;
mod sync;
#[cfg(windows)]
mod tray;
#[cfg(windows)]
mod ui;
#[cfg(windows)]
fn main() {
    if let Err(e) = ui::run() {
        rfd::MessageDialog::new()
            .set_title("Cotes")
            .set_description(format!("{e:#}"))
            .show();
    }
}
#[cfg(not(windows))]
fn main() {
    eprintln!("Cotes requires Windows 10/11")
}
