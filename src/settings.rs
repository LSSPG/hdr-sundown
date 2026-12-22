use std::fs;
use std::io;
use std::path::Path;

pub const DELAYS: [u32; 4] = [3, 10, 30, 60];

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub show_icon: bool,
    pub delay: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Self { show_icon: true, delay: DELAYS[0] }
    }
}

impl Settings {
    pub fn load(file: &Path) -> Self {
        let mut s = Self::default();
        for line in fs::read_to_string(file).unwrap_or_default().lines() {
            let Some((key, value)) = line.split_once('=') else { continue };
            match (key.trim(), value.trim()) {
                ("show_icon", v) => s.show_icon = v != "false",
                ("restore_delay_seconds", v) => s.delay = v.parse().unwrap_or(s.delay).min(3600),
                _ => {}
            }
        }
        s
    }

    pub fn save(&self, file: &Path) -> io::Result<()> {
        fs::write(file, format!("show_icon={}\nrestore_delay_seconds={}\n", self.show_icon, self.delay))
    }
}
