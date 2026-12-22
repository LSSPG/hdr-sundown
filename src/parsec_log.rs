use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub struct ParsecLog {
    current: PathBuf,
    previous: PathBuf,
    position: u64,
    partial: Vec<u8>,
    first: bool,
    guests: usize,
}

impl ParsecLog {
    pub fn new(folder: &Path) -> Self {
        Self {
            current: folder.join("log.txt"),
            previous: folder.join("log.1.txt"),
            position: 0,
            partial: Vec::new(),
            first: true,
            guests: 0,
        }
    }

    pub fn guests(&self) -> usize {
        self.guests
    }
    pub fn reset(&mut self) {
        self.guests = 0;
    }

    pub fn modified(&self) -> Option<SystemTime> {
        fs::metadata(&self.current).and_then(|m| m.modified()).ok()
    }

    pub fn poll(&mut self) -> io::Result<()> {
        if self.first {
            if self.previous.exists() {
                self.read(true, 0)?;
            }
            self.partial.clear();
            self.first = false;
        }
        let length = match fs::metadata(&self.current) {
            Ok(m) => m.len(),
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e),
        };
        if length < self.position {
            // Rotated: finish the old file first.
            if fs::metadata(&self.previous).is_ok_and(|m| m.len() >= self.position) {
                self.read(true, self.position)?;
            }
            self.position = 0;
            self.partial.clear();
        }
        if length > self.position {
            self.position = self.read(false, self.position)?;
        }
        Ok(())
    }

    fn read(&mut self, previous: bool, mut offset: u64) -> io::Result<u64> {
        let mut file = File::open(if previous { &self.previous } else { &self.current })?;
        file.seek(SeekFrom::Start(offset))?;
        let mut buffer = vec![0; 64 * 1024];
        loop {
            let n = file.read(&mut buffer)?;
            if n == 0 {
                return Ok(offset);
            }
            offset += n as u64;
            for piece in buffer[..n].split_inclusive(|&b| b == b'\n') {
                self.partial.extend_from_slice(piece);
                if piece.ends_with(b"\n") {
                    let line = std::mem::take(&mut self.partial);
                    self.line(String::from_utf8_lossy(&line).trim_end());
                }
            }
        }
    }

    fn line(&mut self, line: &str) {
        if line.ends_with("===== Parsec: Started =====") {
            self.guests = 0;
        } else if is_guest_line(line, " connected.") {
            self.guests += 1;
        } else if is_guest_line(line, " disconnected.") {
            self.guests = self.guests.saturating_sub(1);
        }
    }
}

// [I 2026-01-31 12:00:00] name#123 connected.
fn is_guest_line(line: &str, ending: &str) -> bool {
    let Some(user) = line.strip_prefix("[I ").and_then(|l| l.strip_suffix(ending)) else {
        return false;
    };
    let Some((_, id)) = user.rsplit_once('#') else {
        return false;
    };
    !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit())
}
