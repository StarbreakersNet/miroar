//! What the Windows installer registered for the list of installed apps. The updates replace the
//! executable without it, so the app keeps the version of that list right.

#[cfg(windows)]
pub use windows::{exe, record_version};

#[cfg(not(windows))]
pub fn exe() -> Option<std::path::PathBuf> {
    None
}

#[cfg(not(windows))]
pub fn record_version() -> Result<(), String> {
    Ok(())
}

/// The installer writes the folder between quotes.
#[cfg(any(windows, test))]
fn exe_in(location: &str) -> Option<std::path::PathBuf> {
    let folder = location.trim_matches('"');
    (!folder.is_empty()).then(|| std::path::Path::new(folder).join("miroar.exe"))
}

#[cfg(windows)]
mod windows {
    use std::fs;
    use std::path::{Path, PathBuf};

    use windows_registry::CURRENT_USER;

    use super::exe_in;
    use crate::host::boot;

    const KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Miroar";
    const VERSION: &str = "DisplayVersion";

    /// `None`: Miroar was not installed by its installer.
    pub fn exe() -> Option<PathBuf> {
        CURRENT_USER.open(KEY).and_then(|key| key.get_string("InstallLocation")).ok().as_deref().and_then(exe_in)
    }

    /// Only for the installed copy, or the one that the start with Windows runs in its place.
    pub fn record_version() -> Result<(), String> {
        let Some(installed) = exe() else {
            return Ok(());
        };
        let current = std::env::current_exe().map_err(|error| error.to_string())?;
        if !is_same(&current, &installed) && !is_same(&current, &boot::installed_exe()) {
            return Ok(());
        }
        CURRENT_USER
            .options()
            .read()
            .write()
            .open(KEY)
            .and_then(|key| key.set_string(VERSION, env!("CARGO_PKG_VERSION")))
            .map_err(|error| error.message())
    }

    fn is_same(one: &Path, other: &Path) -> bool {
        fs::canonicalize(one).is_ok_and(|one| fs::canonicalize(other).is_ok_and(|other| one == other))
    }
}

#[cfg(test)]
mod tests {
    use super::exe_in;

    #[test]
    fn the_folder_is_read_between_quotes() {
        assert_eq!(exe_in("\"/apps/Miroar\""), Some("/apps/Miroar/miroar.exe".into()));
        assert_eq!(exe_in("\"\""), None);
    }
}
