#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod draw;
#[cfg(windows)]
mod window;

#[cfg(windows)]
fn main() {
    if let Err(error) = window::run() {
        window::show_error(&error.to_string());
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("The desktop overlay requires Windows.");
}
