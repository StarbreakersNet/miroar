//! Notes of the installed version, as published: read with each check and kept for offline reading.
//! Only a cache: without it, the app shows those of its built-in changelogs.

use std::path::{Path, PathBuf};

pub fn dir() -> PathBuf {
    dirs::cache_dir().unwrap_or_else(std::env::temp_dir).join("Miroar").join("notes")
}

fn path(dir: &Path, version: &str) -> PathBuf {
    dir.join(format!("{version}.md"))
}

pub fn load(dir: &Path, version: &str) -> Option<String> {
    std::fs::read_to_string(path(dir, version)).ok().filter(|notes| !notes.trim().is_empty())
}

/// `version`: read from a tag by [`crate::Version::parse`], so digits, dots and a channel name.
pub fn save(dir: &Path, version: &str, notes: &str) {
    if notes.trim().is_empty() || load(dir, version).as_deref() == Some(notes) {
        return;
    }
    let written = std::fs::create_dir_all(dir).and_then(|()| std::fs::write(path(dir, version), notes));
    if let Err(error) = written {
        log::warn!("Cannot keep the notes of version {version:?}: {error}");
    }
}

pub fn remove_others(dir: &Path, version: &str) {
    let kept = path(dir, version);
    let files = std::fs::read_dir(dir).into_iter().flatten().flatten();
    for file in files.map(|entry| entry.path()).filter(|file| *file != kept) {
        let _ = std::fs::remove_file(file);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_notes_of_the_installed_version_are_kept() {
        let dir = std::env::temp_dir().join(format!("miroar-notes-{}", std::process::id()));
        save(&dir, "0.11.0", "old");
        save(&dir, "0.12.0-beta.1", "new");
        save(&dir, "0.12.0-beta.1", " ");
        remove_others(&dir, "0.12.0-beta.1");
        assert_eq!(load(&dir, "0.11.0"), None);
        assert_eq!(load(&dir, "0.12.0-beta.1").as_deref(), Some("new"));
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(load(&dir, "0.12.0-beta.1"), None);
    }
}
