use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;

pub struct Display<T> {
    pub path: String,
    pub name: String,
    pub hdr_on: bool,
    pub target: T,
}

pub trait Displays {
    type Target;
    fn list(&self) -> Vec<Display<Self::Target>>;
    fn set_hdr(&self, display: &Display<Self::Target>, on: bool) -> bool;
}

pub struct Switcher<D> {
    pub displays: D,
    state_file: PathBuf,
    log: fn(&str),
    to_restore: Vec<String>,
    refused: HashSet<String>,
    idle_ticks: u32,
    was_connected: Option<bool>,
}

impl<D: Displays> Switcher<D> {
    pub fn new(displays: D, state_file: PathBuf, log: fn(&str)) -> Self {
        let to_restore = fs::read_to_string(&state_file)
            .unwrap_or_default()
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(String::from)
            .collect();
        Self { displays, state_file, log, to_restore, refused: HashSet::new(), idle_ticks: 0, was_connected: None }
    }
    pub fn tick(&mut self, connected: bool, delay: u32) {
        if self.was_connected != Some(connected) {
            (self.log)(if connected { "Parsec guest connected" } else { "No Parsec guest connected" });
            self.was_connected = Some(connected);
            self.idle_ticks = 0;
            self.refused.clear();
        }
        if connected {
            for d in self.displays.list().into_iter().filter(|d| d.hdr_on) {
                if !self.to_restore.contains(&d.path) {
                    self.to_restore.push(d.path.clone());
                    if !self.save() {
                        self.to_restore.pop();
                        continue; // without a record, HDR could never be restored
                    }
                }
                self.apply(&d, false);
            }
        } else if !self.to_restore.is_empty() {
            self.idle_ticks = self.idle_ticks.saturating_add(1);
            if self.idle_ticks > delay {
                self.restore();
            }
        }
    }
    pub fn restore(&mut self) {
        for d in self.displays.list() {
            if !self.to_restore.contains(&d.path) {
                continue;
            }
            if d.hdr_on {
                self.to_restore.retain(|p| *p != d.path);
                self.save();
                (self.log)(&format!("Restored: {}", d.name));
            } else {
                self.apply(&d, true); // confirmed on the next call
            }
        }
    }

    fn save(&self) -> bool {
        let result = fs::write(&self.state_file, self.to_restore.join("\n"));
        if let Err(e) = &result {
            (self.log)(&format!("Could not save restore.txt: {e}"));
        }
        result.is_ok()
    }

    fn apply(&mut self, d: &Display<D::Target>, on: bool) {
        let word = if on { "on" } else { "off" };
        if self.displays.set_hdr(d, on) {
            self.refused.remove(&d.path);
            (self.log)(&format!("HDR {word}: {}", d.name));
        } else if self.refused.insert(d.path.clone()) {
            (self.log)(&format!("HDR {word} refused, retrying: {}", d.name));
        }
    }
}
