//! One side's files: `host-2026-12-17.log`, then `host-2026-12-17.1.log` once the first
//! exceeds [`MAX_FILE_BYTES`]. A new file every day; the oldest are deleted beyond
//! [`MAX_FILES`] files or [`MAX_TOTAL_BYTES`].

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

pub const MAX_FILE_BYTES: u64 = 8 * 1024 * 1024;
pub const MAX_FILES: usize = 20;
pub const MAX_TOTAL_BYTES: u64 = 64 * 1024 * 1024;

/// Chronological order of a file: its date, then its part number within the day.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct FileKey {
    pub date: String,
    pub part: u32,
}

#[derive(Debug, Clone)]
pub struct LogDir {
    pub dir: PathBuf,
    /// `host` or `client`.
    pub prefix: &'static str,
}

impl LogDir {
    pub fn file_name(&self, key: &FileKey) -> String {
        match key.part {
            0 => format!("{}-{}.log", self.prefix, key.date),
            part => format!("{}-{}.{part}.log", self.prefix, key.date),
        }
    }

    pub fn key_of(&self, name: &str) -> Option<FileKey> {
        let stem = name.strip_prefix(self.prefix)?.strip_prefix('-')?.strip_suffix(".log")?;
        let (date, part) = match stem.split_once('.') {
            Some((date, part)) => (date, part.parse().ok().filter(|&part| part > 0)?),
            None => (stem, 0),
        };
        let is_date = date.len() == 10 && date.chars().all(|c| c.is_ascii_digit() || c == '-');
        is_date.then(|| FileKey { date: date.to_owned(), part })
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }

    /// This side's files, oldest first. Only these names are ever opened.
    pub fn list(&self) -> Vec<String> {
        let Ok(entries) = fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        let mut files: Vec<(FileKey, String)> = entries
            .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
            .filter_map(|name| Some((self.key_of(&name)?, name)))
            .collect();
        files.sort();
        files.into_iter().map(|(_, name)| name).collect()
    }

    /// Deletes the oldest files beyond the limits; `keep` (the current file) stays.
    pub fn prune(&self, keep: &str) {
        let mut files: Vec<(String, u64)> = self
            .list()
            .into_iter()
            .map(|name| {
                let size = fs::metadata(self.path(&name)).map_or(0, |meta| meta.len());
                (name, size)
            })
            .collect();
        let mut total: u64 = files.iter().map(|(_, size)| size).sum();
        while files.len() > MAX_FILES || total > MAX_TOTAL_BYTES {
            let (name, size) = files.remove(0);
            if name == keep {
                break;
            }
            let _ = fs::remove_file(self.path(&name));
            total -= size;
        }
    }
}

/// The file being written, switched when the day changes or when it is full.
pub struct Writer {
    dir: LogDir,
    current: Option<(FileKey, File, u64)>,
}

impl Writer {
    pub fn new(dir: LogDir) -> Self {
        let _ = fs::create_dir_all(&dir.dir);
        Self { dir, current: None }
    }

    pub fn write(&mut self, date: &str, line: &str) -> io::Result<()> {
        let len = line.len() as u64;
        let is_full = |key: &FileKey, size: u64| key.date != date || (size > 0 && size + len > MAX_FILE_BYTES);
        if self.current.as_ref().is_none_or(|(key, _, size)| is_full(key, *size)) {
            self.current = Some(self.open(date, len)?);
        }
        let (_, file, size) = self.current.as_mut().expect("file opened just above");
        file.write_all(line.as_bytes())?;
        *size += len;
        Ok(())
    }

    /// Resumes the day's last file if it has room, otherwise starts a new one.
    fn open(&mut self, date: &str, len: u64) -> io::Result<(FileKey, File, u64)> {
        let last_today = self.dir.list().into_iter().rev().find_map(|name| {
            let key = self.dir.key_of(&name)?;
            (key.date == date).then_some(key)
        });
        let key = match last_today {
            Some(key) => {
                let size = fs::metadata(self.dir.path(&self.dir.file_name(&key))).map_or(0, |meta| meta.len());
                if size + len > MAX_FILE_BYTES { FileKey { date: key.date, part: key.part + 1 } } else { key }
            }
            None => FileKey { date: date.to_owned(), part: 0 },
        };
        let name = self.dir.file_name(&key);
        let file = OpenOptions::new().create(true).append(true).open(self.dir.path(&name))?;
        let size = file.metadata()?.len();
        self.dir.prune(&name);
        Ok((key, file, size))
    }
}

pub fn file_len(path: &Path) -> u64 {
    fs::metadata(path).map_or(0, |meta| meta.len())
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn temp_dir(name: &str) -> LogDir {
        let dir = std::env::temp_dir().join(format!("miroar-logging-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        LogDir { dir, prefix: "host" }
    }

    #[test]
    fn names_sort_by_date_then_part() {
        let dir = temp_dir("names");
        for name in ["host-2026-12-17.1.log", "host-2026-12-17.log", "host-2026-12-16.log", "client-2026-12-18.log"] {
            fs::write(dir.path(name), "").unwrap();
        }
        fs::write(dir.path("host-2026-12-17.0.log"), "").unwrap();
        fs::write(dir.path("notes.txt"), "").unwrap();
        assert_eq!(dir.list(), ["host-2026-12-16.log", "host-2026-12-17.log", "host-2026-12-17.1.log"]);
    }

    #[test]
    fn a_new_day_opens_a_new_file() {
        let dir = temp_dir("days");
        let mut writer = Writer::new(dir.clone());
        writer.write("2026-12-16", "a\n").unwrap();
        writer.write("2026-12-17", "b\n").unwrap();
        writer.write("2026-12-17", "c\n").unwrap();
        assert_eq!(dir.list(), ["host-2026-12-16.log", "host-2026-12-17.log"]);
        assert_eq!(fs::read_to_string(dir.path("host-2026-12-17.log")).unwrap(), "b\nc\n");
    }

    #[test]
    fn a_full_file_continues_in_the_next_part() {
        let dir = temp_dir("parts");
        let big = "x".repeat(MAX_FILE_BYTES as usize - 1) + "\n";
        let mut writer = Writer::new(dir.clone());
        writer.write("2026-12-17", &big).unwrap();
        writer.write("2026-12-17", "next\n").unwrap();
        assert_eq!(dir.list(), ["host-2026-12-17.log", "host-2026-12-17.1.log"]);

        let mut restarted = Writer::new(dir.clone());
        restarted.write("2026-12-17", "after restart\n").unwrap();
        assert_eq!(fs::read_to_string(dir.path("host-2026-12-17.1.log")).unwrap(), "next\nafter restart\n");
    }

    #[test]
    fn old_files_are_pruned() {
        let dir = temp_dir("prune");
        for day in 1..=(MAX_FILES + 3) {
            fs::write(dir.path(&format!("host-2026-11-{day:02}.log")), "line\n").unwrap();
        }
        dir.prune("host-2026-11-23.log");
        let files = dir.list();
        assert_eq!(files.len(), MAX_FILES);
        assert_eq!(files[0], "host-2026-11-04.log");
    }
}
