use crate::parsec_log::ParsecLog;
use crate::settings::Settings;
use crate::switcher::{Display, Displays, Switcher};
use std::cell::{Cell, RefCell};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;

const STARTED: &str = "[F 2026-01-31 07:25:01] ===== Parsec: Started =====\n";
const MSI: &str = "MSI";

#[derive(Default)]
struct Fake {
    /// name, HDR on, plugged in
    monitors: RefCell<Vec<(&'static str, bool, bool)>>,
    refuse: Cell<bool>,
}

impl Displays for Fake {
    type Target = usize;
    fn list(&self) -> Vec<Display<usize>> {
        let all = self.monitors.borrow();
        let present = all.iter().enumerate().filter(|(_, m)| m.2);
        present.map(|(i, m)| Display { path: m.0.into(), name: m.0.into(), hdr_on: m.1, target: i }).collect()
    }
    fn set_hdr(&self, d: &Display<usize>, on: bool) -> bool {
        if !self.refuse.get() {
            self.monitors.borrow_mut()[d.target].1 = on;
        }
        !self.refuse.get()
    }
}

struct World {
    folder: PathBuf,
    log: ParsecLog,
    switcher: Switcher<Fake>,
}

impl World {
    fn new(test: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("hdr-sundown-{}-{test}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("log.txt"), STARTED).unwrap();
        let fake = Fake::default();
        *fake.monitors.borrow_mut() = vec![(MSI, true, true), ("SDR", false, true)];
        Self { log: ParsecLog::new(&folder), switcher: Switcher::new(fake, folder.join("restore.txt"), |_| {}), folder }
    }

    fn write(&self, text: &str) {
        let mut f = OpenOptions::new().append(true).create(true).open(self.folder.join("log.txt")).unwrap();
        f.write_all(text.as_bytes()).unwrap();
    }

    fn guest(&self, name: &str, what: &str) {
        self.write(&format!("[I 2026-01-31 11:42:55] {name} {what}.\n"));
    }

    fn ticks(&mut self, n: u32) {
        for _ in 0..n {
            self.log.poll().unwrap();
            self.switcher.tick(self.log.guests() > 0, 3);
        }
    }

    fn hdr(&self) -> bool {
        self.switcher.displays.monitors.borrow()[0].1
    }

    fn pending(&self) -> String {
        fs::read_to_string(self.folder.join("restore.txt")).unwrap_or_default()
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

#[test]
fn off_while_connected_and_on_afterwards() {
    let mut w = World::new("basic");
    w.ticks(5);
    assert!(w.hdr(), "idle leaves HDR alone");
    w.guest("홍길동#123", "connected");
    w.ticks(1);
    assert!(!w.hdr());
    w.guest("홍길동#123", "disconnected");
    w.ticks(3);
    assert!(!w.hdr(), "waits for the delay");
    w.ticks(2);
    assert!(w.hdr());
    assert_eq!(w.pending(), "");
    assert!(!w.switcher.displays.monitors.borrow()[1].1, "a monitor without HDR is never switched on");
}

#[test]
fn half_written_line_is_ignored_until_complete() {
    let mut w = World::new("partial");
    w.write("[I 2026-01-31 11:42:55] a#1 conn");
    w.ticks(1);
    assert!(w.hdr());
    w.write("ected.\n");
    w.ticks(1);
    assert!(!w.hdr());
}

#[test]
fn waits_for_the_last_guest() {
    let mut w = World::new("guests");
    w.guest("a#1", "connected");
    w.guest("b#2", "connected");
    w.guest("b#2", "disconnected");
    w.ticks(10);
    assert!(!w.hdr());
    w.guest("a#1", "disconnected");
    w.ticks(5);
    assert!(w.hdr());
}

#[test]
fn hdr_turned_on_mid_session_goes_off_again() {
    let mut w = World::new("mid");
    w.guest("a#1", "connected");
    w.ticks(1);
    w.switcher.displays.monitors.borrow_mut()[0].1 = true;
    w.ticks(1);
    assert!(!w.hdr());
}

#[test]
fn powered_off_or_refusing_monitor_is_restored_later() {
    let mut w = World::new("absent");
    w.guest("a#1", "connected");
    w.ticks(1);
    w.switcher.displays.monitors.borrow_mut()[0].2 = false;
    w.guest("a#1", "disconnected");
    w.ticks(10);
    assert_eq!(w.pending(), MSI);
    w.switcher.displays.monitors.borrow_mut()[0].2 = true;
    w.switcher.displays.refuse.set(true);
    w.ticks(3);
    assert_eq!(w.pending(), MSI);
    w.switcher.displays.refuse.set(false);
    w.ticks(2);
    assert!(w.hdr());
    assert_eq!(w.pending(), "");
}

#[test]
fn survives_a_restart_of_either_program() {
    let mut w = World::new("restart");
    w.guest("a#1", "connected");
    w.ticks(1);
    let displays = std::mem::take(&mut w.switcher.displays);
    w.switcher = Switcher::new(displays, w.folder.join("restore.txt"), |_| {});
    w.log = ParsecLog::new(&w.folder);
    w.ticks(1);
    assert_eq!(w.log.guests(), 1);
    assert!(!w.hdr());
    w.write(STARTED);
    w.ticks(5);
    assert!(w.hdr());
}

#[test]
fn follows_log_rotation() {
    let mut w = World::new("rotation");
    w.guest("a#1", "connected");
    w.ticks(1);
    fs::rename(w.folder.join("log.txt"), w.folder.join("log.1.txt")).unwrap();
    w.guest("a#1", "disconnected");
    w.ticks(5);
    assert_eq!(w.log.guests(), 0);
    assert!(w.hdr());
}

#[test]
fn other_log_lines_are_not_guests() {
    let mut w = World::new("other");
    w.write("[D 2026-01-31 07:25:01] IPC AS Client Connected.\n");
    w.write("[I 2026-01-31 07:25:01] a#1 failed to connect (-6033).\n");
    w.write("[I 2026-01-31 07:25:01] Virtual tablet removed due to client disconnect\n");
    w.ticks(1);
    assert_eq!(w.log.guests(), 0);
}

#[test]
fn settings_round_trip_and_bad_input() {
    let w = World::new("settings");
    let file = w.folder.join("settings.ini");
    assert_eq!(Settings::load(&file), Settings::default());
    let s = Settings { show_icon: false, delay: 30 };
    s.save(&file).unwrap();
    assert_eq!(Settings::load(&file), s);
    fs::write(&file, "restore_delay_seconds=abc\nnonsense\n").unwrap();
    assert_eq!(Settings::load(&file), Settings::default());
}
