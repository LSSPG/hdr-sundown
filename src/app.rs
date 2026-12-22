use crate::displays::WindowsDisplays;
use crate::parsec_log::ParsecLog;
use crate::settings::{Settings, DELAYS};
use crate::setup;
use crate::switcher::Switcher;
use crate::util::*;
use std::cell::RefCell;
use std::path::PathBuf;
use std::process::Command;
use std::sync::OnceLock;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{CreateMutexW, OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const CLASS: PCWSTR = w!("HdrSundownWindow");
const MUTEX: PCWSTR = w!(r"Local\HdrSundown");

const TRAY: u32 = WM_APP + 1;
const SHOW_ICON: u32 = WM_APP + 2;
pub const QUIT_FOR_UPDATE: u32 = WM_APP + 3;
pub const QUIT_AND_RESTORE: u32 = WM_APP + 4;

const PAUSE: usize = 1;
const AUTOSTART: usize = 2;
const HIDE_ICON: usize = 3;
const OPEN_LOG: usize = 4;
const HOMEPAGE: usize = 5;
const UNINSTALL: usize = 6;
const EXIT: usize = 7;
const DELAY: usize = 100;

#[derive(Clone, Copy, PartialEq)]
enum Status {
    NoParsec,
    Waiting,
    Connected,
    Paused,
}

impl Status {
    fn text(self) -> &'static str {
        match self {
            Status::NoParsec => tr("Parsec 기록을 찾을 수 없음", "Parsec log not found"),
            Status::Waiting => tr("대기 중", "Waiting for a connection"),
            Status::Connected => tr("Parsec 접속 중 - HDR 끔", "Parsec connected - HDR off"),
            Status::Paused => tr("일시 중지됨", "Paused"),
        }
    }
}

struct App {
    window: HWND,
    logs: Vec<ParsecLog>,
    switcher: Switcher<WindowsDisplays>,
    settings: Settings,
    status: Status,
    paused: bool,
    icon_added: bool,
    last_error: String,
}

thread_local!(static STATE: RefCell<Option<App>> = const { RefCell::new(None) });

// Skips `f` if Windows re-enters the window procedure.
fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    STATE.with(|s| s.try_borrow_mut().ok()?.as_mut().map(f))
}

fn settings_file() -> PathBuf {
    install_folder().join("settings.ini")
}

impl App {
    fn new(window: HWND) -> Self {
        let logs = ["APPDATA", "PROGRAMDATA"].map(|v| ParsecLog::new(&env_folder(v).join("Parsec")));
        Self {
            window,
            logs: logs.into(),
            switcher: Switcher::new(WindowsDisplays, install_folder().join("restore.txt"), log),
            settings: Settings::load(&settings_file()),
            status: Status::Waiting,
            paused: false,
            icon_added: false,
            last_error: String::new(),
        }
    }

    fn tick(&mut self) {
        let newest = self.logs.iter_mut().filter(|l| l.modified().is_some()).max_by_key(|l| l.modified());
        let mut status = Status::NoParsec;
        if let Some(parsec) = newest {
            match parsec.poll() {
                Ok(()) => self.last_error.clear(),
                Err(e) => {
                    if e.to_string() != self.last_error {
                        self.last_error = e.to_string();
                        log(&format!("Could not read the Parsec log: {e}"));
                    }
                    return;
                }
            }
            if parsec.guests() > 0 && !parsec_running() {
                parsec.reset();
            }
            status = if parsec.guests() > 0 { Status::Connected } else { Status::Waiting };
        }
        if self.paused {
            status = Status::Paused;
        }
        self.switcher.tick(status == Status::Connected, if self.paused { 0 } else { self.settings.delay });
        if status != self.status || self.icon_added != self.settings.show_icon {
            self.status = status;
            self.update_icon();
        }
    }

    fn save_settings(&self) {
        if let Err(e) = self.settings.save(&settings_file()) {
            log(&format!("Could not save settings: {e}"));
        }
    }

    fn icon_data(&self) -> NOTIFYICONDATAW {
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.window,
            uID: 1,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: TRAY,
            ..Default::default()
        };
        let tip = format!("{APP}\n{}", self.status.text());
        for (to, from) in data.szTip.iter_mut().take(127).zip(tip.encode_utf16()) {
            *to = from;
        }
        let id = if self.status == Status::Waiting { 1 } else { 2 };
        unsafe {
            let module = GetModuleHandleW(None).unwrap_or_default();
            let (x, y) = (GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON));
            if let Ok(icon) = LoadImageW(Some(module.into()), PCWSTR(id as _), IMAGE_ICON, x, y, LR_SHARED) {
                data.hIcon = HICON(icon.0);
            }
        }
        data
    }

    fn update_icon(&mut self) {
        let data = self.icon_data();
        unsafe {
            if !self.settings.show_icon {
                let _ = Shell_NotifyIconW(NIM_DELETE, &data);
                self.icon_added = false;
            } else if self.icon_added {
                let _ = Shell_NotifyIconW(NIM_MODIFY, &data);
            } else {
                // Fails while the taskbar is still loading at sign-in. Retried on the next tick.
                self.icon_added = Shell_NotifyIconW(NIM_ADD, &data).as_bool();
            }
        }
    }
}

fn parsec_running() -> bool {
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return true;
        };
        let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut found = false;
        let mut more = Process32FirstW(snapshot, &mut entry).is_ok();
        while more && !found {
            let end = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(0);
            found = String::from_utf16_lossy(&entry.szExeFile[..end]).eq_ignore_ascii_case("parsecd.exe");
            more = Process32NextW(snapshot, &mut entry).is_ok();
        }
        let _ = CloseHandle(snapshot);
        found
    }
}

fn is_running() -> bool {
    unsafe {
        OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, MUTEX).is_ok_and(|h| {
            let _ = CloseHandle(h);
            true
        })
    }
}

fn post_to_running(message: u32) {
    unsafe {
        if let Ok(window) = FindWindowW(CLASS, None) {
            let _ = PostMessageW(Some(window), message, WPARAM(0), LPARAM(0));
        }
    }
}

pub fn stop_running(message: u32) -> Result<(), Box<dyn std::error::Error>> {
    if is_running() {
        post_to_running(message);
        if !setup::wait_until(|| !is_running()) {
            return Err(tr("실행 중인 프로그램이 종료되지 않습니다.", "The running copy did not quit.").into());
        }
    }
    Ok(())
}

pub fn run(background: bool) -> windows::core::Result<()> {
    unsafe {
        let _mutex = CreateMutexW(None, false, MUTEX)?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            if !background {
                post_to_running(SHOW_ICON);
            }
            return Ok(());
        }
        let module = GetModuleHandleW(None)?;
        let class = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: module.into(),
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassW(&class);
        // Message-only windows do not receive TaskbarCreated.
        let window = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            CLASS,
            &HSTRING::from(APP),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(module.into()),
            None,
        )?;
        log(concat!("Started ", env!("CARGO_PKG_VERSION")));
        let mut app = App::new(window);
        if !background && !app.settings.show_icon {
            app.settings.show_icon = true;
            app.save_settings();
        }
        STATE.with(|s| *s.borrow_mut() = Some(app));
        with(App::tick);
        SetTimer(Some(window), 1, 1000, None);

        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        Ok(())
    }
}

fn taskbar_created() -> u32 {
    static ID: OnceLock<u32> = OnceLock::new();
    *ID.get_or_init(|| unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) })
}

extern "system" fn window_proc(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_TIMER => {
            with(App::tick);
        }
        TRAY if matches!(lparam.0 as u32, WM_LBUTTONUP | WM_RBUTTONUP) => show_menu(window),
        TRAY => {}
        SHOW_ICON => {
            with(|app| {
                app.settings.show_icon = true;
                app.save_settings();
                app.update_icon();
            });
        }
        QUIT_FOR_UPDATE => quit(window, false),
        QUIT_AND_RESTORE => quit(window, true),
        WM_DESTROY => unsafe { PostQuitMessage(0) },
        m if m == taskbar_created() => {
            with(|app| {
                app.icon_added = false;
                app.update_icon();
            });
        }
        _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
    LRESULT(0)
}

fn quit(window: HWND, restore: bool) {
    with(|app| {
        if restore {
            app.switcher.restore();
            app.switcher.restore(); // confirms the first call and forgets the monitor
        }
        app.settings.show_icon = false;
        app.update_icon();
    });
    log("Stopped");
    let _ = unsafe { DestroyWindow(window) };
}

fn show_menu(window: HWND) {
    let Some((status, paused, delay)) = with(|a| (a.status, a.paused, a.settings.delay)) else { return };
    // The timer fires while the menu is open, so STATE must not be borrowed here.
    let choice = unsafe {
        let (Ok(menu), Ok(delays)) = (CreatePopupMenu(), CreatePopupMenu()) else { return };
        let add = |menu, flags, id, text: &str| {
            let _ = AppendMenuW(menu, flags, id, &HSTRING::from(text));
        };
        let check = |on| if on { MF_STRING | MF_CHECKED } else { MF_STRING };
        for seconds in DELAYS {
            let label = format!("{seconds}{}", tr("초", " seconds"));
            add(delays, check(seconds == delay), DELAY + seconds as usize, &label);
        }
        add(menu, MF_STRING | MF_GRAYED, 0, &format!("{} - {}", APP, status.text()));
        add(menu, MF_SEPARATOR, 0, "");
        add(menu, check(paused), PAUSE, tr("일시 중지", "Pause"));
        add(menu, check(setup::autostart()), AUTOSTART, tr("Windows 시작 시 자동 실행", "Start with Windows"));
        add(menu, MF_POPUP, delays.0 as usize, tr("연결이 끊긴 뒤 HDR을 켜기까지", "Turn HDR back on after"));
        add(menu, MF_STRING, HIDE_ICON, tr("이 아이콘 숨기기", "Hide this icon"));
        add(menu, MF_SEPARATOR, 0, "");
        add(menu, MF_STRING, OPEN_LOG, tr("동작 기록 보기", "Show log"));
        add(menu, MF_STRING, HOMEPAGE, tr("도움말 (GitHub)", "Help (GitHub)"));
        add(menu, MF_STRING, UNINSTALL, tr("프로그램 제거...", "Uninstall..."));
        add(menu, MF_STRING, EXIT, tr("종료", "Quit"));

        let mut at = POINT::default();
        let _ = GetCursorPos(&mut at);
        // Without this the menu stays open after an outside click.
        let _ = SetForegroundWindow(window);
        let choice =
            TrackPopupMenu(menu, TPM_RETURNCMD | TPM_NONOTIFY | TPM_BOTTOMALIGN, at.x, at.y, None, window, None);
        let _ = DestroyMenu(menu);
        choice.0 as usize
    };
    run_command(window, choice);
}

fn run_command(window: HWND, choice: usize) {
    match choice {
        PAUSE => {
            with(|app| {
                app.paused = !app.paused;
                log(if app.paused { "Paused" } else { "Resumed" });
                app.tick();
            });
        }
        AUTOSTART => {
            if let Err(e) = setup::set_autostart(!setup::autostart()) {
                message(&e.to_string(), MB_OK | MB_ICONERROR);
            }
        }
        HIDE_ICON => {
            let text = tr(
                "아이콘을 숨길까요?\n시작 메뉴에서 HDR Sundown을 실행하면 다시 보입니다.",
                "Hide the icon?\nOpen HDR Sundown from the Start menu to show it again.",
            );
            if message(text, MB_YESNO | MB_ICONQUESTION) {
                with(|app| {
                    app.settings.show_icon = false;
                    app.save_settings();
                    app.update_icon();
                });
            }
        }
        OPEN_LOG => open(&HSTRING::from(log_file().as_path())),
        HOMEPAGE => open(&HSTRING::from(env!("CARGO_PKG_REPOSITORY"))),
        UNINSTALL => {
            let _ = Command::new(setup::installed_exe()).arg("--uninstall").spawn();
        }
        EXIT => quit(window, true),
        c if c > DELAY => {
            with(|app| {
                app.settings.delay = (c - DELAY) as u32;
                app.save_settings();
            });
        }
        _ => {}
    }
}

fn open(target: &HSTRING) {
    unsafe { ShellExecuteW(None, w!("open"), target, None, None, SW_SHOWNORMAL) };
}
