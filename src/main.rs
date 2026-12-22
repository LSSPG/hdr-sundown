#![windows_subsystem = "windows"]

mod app;
mod displays;
mod parsec_log;
mod settings;
mod setup;
mod switcher;
#[cfg(test)]
mod tests;
mod util;

use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK};

fn main() {
    let has = |name: &str| std::env::args().skip(1).any(|a| a == name);
    let quiet = has("--quiet");
    if has("--uninstall") {
        setup::uninstall(quiet);
    } else if has("--install") || !setup::running_installed_copy() {
        setup::install(quiet);
    } else if let Err(e) = app::run(has("--background")) {
        util::log(&format!("Could not start: {e}"));
        util::message(&e.to_string(), MB_OK | MB_ICONERROR);
    }
}
