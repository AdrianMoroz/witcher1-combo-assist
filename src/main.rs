#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(windows)]
mod platform;

#[cfg(windows)]
fn main() {
    platform::gui::launch();
}

#[cfg(not(windows))]
fn main() {
    eprintln!("This utility requires Windows. Portable tests can run on other platforms.");
}
