use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use windows::core::HSTRING;
use windows::Win32::Globalization::GetUserDefaultUILanguage;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const APP: &str = "HDR Sundown";

pub fn tr(korean: &'static str, english: &'static str) -> &'static str {
    const KOREAN: u16 = 0x12;
    if unsafe { GetUserDefaultUILanguage() } & 0x3ff == KOREAN {
        korean
    } else {
        english
    }
}

pub fn env_folder(name: &str) -> PathBuf {
    std::env::var_os(name).map(PathBuf::from).unwrap_or_default()
}

pub fn install_folder() -> PathBuf {
    env_folder("LOCALAPPDATA").join("HdrSundown")
}

pub fn log_file() -> PathBuf {
    install_folder().join("switch.log")
}

pub fn log(message: &str) {
    let file = log_file();
    if fs::metadata(&file).is_ok_and(|m| m.len() > 200_000) {
        let _ = fs::remove_file(&file);
    }
    let t = unsafe { GetLocalTime() };
    if let Ok(mut f) = OpenOptions::new().append(true).create(true).open(file) {
        let _ = writeln!(
            f,
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02} {message}",
            t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
        );
    }
}

pub fn message(text: &str, style: MESSAGEBOX_STYLE) -> bool {
    let answer =
        unsafe { MessageBoxW(None, &HSTRING::from(text), &HSTRING::from(APP), style | MB_SETFOREGROUND | MB_TOPMOST) };
    answer == IDYES || answer == IDOK
}
