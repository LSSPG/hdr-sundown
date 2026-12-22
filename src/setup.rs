use crate::app;
use crate::util::*;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread::sleep;
use std::time::Duration;
use windows::core::{Interface, HSTRING};
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows_registry::CURRENT_USER;

type Outcome = Result<(), Box<dyn std::error::Error>>;

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\HdrSundown";
const VALUE: &str = "HdrSundown";

pub fn installed_exe() -> PathBuf {
    install_folder().join("HdrSundown.exe")
}

pub fn running_installed_copy() -> bool {
    let same = |a: &Path, b: &Path| a.to_string_lossy().eq_ignore_ascii_case(&b.to_string_lossy());
    std::env::current_exe().is_ok_and(|me| same(&me, &installed_exe()))
}

pub fn autostart() -> bool {
    CURRENT_USER.open(RUN).is_ok_and(|k| k.get_string(VALUE).is_ok())
}

pub fn set_autostart(on: bool) -> Outcome {
    let key = CURRENT_USER.create(RUN)?;
    if on {
        key.set_string(VALUE, format!("\"{}\" --background", installed_exe().display()))?;
    } else if autostart() {
        key.remove_value(VALUE)?;
    }
    Ok(())
}

pub fn install(quiet: bool) {
    let update = installed_exe().exists();
    let question = if update {
        tr("이미 설치되어 있습니다. 이 버전으로 바꿀까요?", "Already installed. Replace it with this version?")
    } else {
        tr(
            "HDR Sundown을 설치할까요?\nParsec 접속 중에 HDR을 끕니다.",
            "Install HDR Sundown?\nIt turns HDR off during Parsec sessions.",
        )
    };
    if !quiet && !message(question, MB_YESNO | MB_ICONQUESTION) {
        return;
    }
    match install_files(update) {
        Ok(()) if quiet => {}
        Ok(()) => {
            message(
                tr(
                    "설치했습니다. 설정은 작업 표시줄의 해 아이콘에 있습니다.",
                    "Installed. Settings are under the sun icon in the taskbar.",
                ),
                MB_OK | MB_ICONINFORMATION,
            );
        }
        Err(e) => fail(tr("설치하지 못했습니다.", "Could not install."), &*e, quiet),
    }
}

fn install_files(update: bool) -> Outcome {
    app::stop_running(app::QUIT_FOR_UPDATE)?;
    fs::create_dir_all(install_folder())?;
    let program = fs::read(std::env::current_exe()?)?;
    if !running_installed_copy() {
        fs::write(installed_exe(), &program)?;
    }
    if !update || autostart() {
        set_autostart(true)?;
    }
    let exe = installed_exe().display().to_string();
    let key = CURRENT_USER.create(UNINSTALL)?;
    key.set_string("DisplayName", APP)?;
    key.set_string("DisplayVersion", env!("CARGO_PKG_VERSION"))?;
    key.set_string("DisplayIcon", &exe)?;
    key.set_string("Publisher", "LSSPG")?;
    key.set_string("URLInfoAbout", env!("CARGO_PKG_REPOSITORY"))?;
    key.set_string("InstallLocation", install_folder().display().to_string())?;
    key.set_string("UninstallString", format!("\"{exe}\" --uninstall"))?;
    key.set_string("QuietUninstallString", format!("\"{exe}\" --uninstall --quiet"))?;
    key.set_u32("EstimatedSize", program.len() as u32 / 1024)?;
    key.set_u32("NoModify", 1)?;
    key.set_u32("NoRepair", 1)?;
    create_shortcut()?;

    Command::new(installed_exe()).current_dir(install_folder()).spawn()?;
    Ok(())
}

pub fn uninstall(quiet: bool) {
    let question = tr("HDR Sundown을 제거할까요?", "Remove HDR Sundown?");
    if !quiet && !message(question, MB_YESNO | MB_ICONQUESTION) {
        return;
    }
    if let Err(e) = app::stop_running(app::QUIT_AND_RESTORE) {
        return fail(tr("제거하지 못했습니다.", "Could not remove it."), &*e, quiet);
    }
    let pending = fs::read_to_string(install_folder().join("restore.txt")).unwrap_or_default();
    if !quiet && !pending.trim().is_empty() {
        let anyway = tr(
            "모니터가 꺼져 있어 HDR을 다시 켜지 못했습니다.\n그래도 제거할까요?",
            "The monitor is off, so HDR could not be turned back on.\nRemove anyway?",
        );
        if !message(anyway, MB_YESNO | MB_ICONWARNING) {
            let _ = Command::new(installed_exe()).arg("--background").spawn();
            return;
        }
    }
    match remove_files() {
        Ok(()) if quiet => {}
        Ok(()) => {
            message(tr("제거했습니다.", "Removed."), MB_OK | MB_ICONINFORMATION);
        }
        Err(e) => fail(tr("일부 파일을 지우지 못했습니다.", "Some files could not be removed."), &*e, quiet),
    }
}

fn remove_files() -> Outcome {
    set_autostart(false)?;
    let _ = CURRENT_USER.remove_tree(UNINSTALL);
    let _ = fs::remove_file(shortcut());
    let temp = std::env::temp_dir();
    std::env::set_current_dir(&temp)?;
    if running_installed_copy() {
        // A running exe cannot be deleted, only moved.
        fs::rename(installed_exe(), temp.join(format!("HdrSundown-removed-{}.exe", std::process::id())))?;
    }
    if install_folder().exists() {
        fs::remove_dir_all(install_folder())?;
    }
    Ok(())
}

fn fail(what: &str, error: &dyn std::error::Error, quiet: bool) {
    if !quiet {
        message(&format!("{what}\n\n{error}"), MB_OK | MB_ICONERROR);
    }
    std::process::exit(1);
}

fn shortcut() -> PathBuf {
    env_folder("APPDATA").join(r"Microsoft\Windows\Start Menu\Programs\HDR Sundown.lnk")
}

fn create_shortcut() -> windows::core::Result<()> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(&HSTRING::from(installed_exe().as_path()))?;
        link.SetWorkingDirectory(&HSTRING::from(install_folder().as_path()))?;
        link.cast::<IPersistFile>()?.Save(&HSTRING::from(shortcut().as_path()), true)
    }
}

pub fn wait_until(done: impl Fn() -> bool) -> bool {
    for _ in 0..50 {
        if done() {
            return true;
        }
        sleep(Duration::from_millis(100));
    }
    done()
}
