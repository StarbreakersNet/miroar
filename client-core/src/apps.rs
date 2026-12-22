//! Finds the applications installed on this client, for the commands that call them.

use std::path::{Path, PathBuf};

/// The executable of the application with this bundle identifier: the running copy first, then an
/// installed one. `None` when there is none, or on a system without bundle identifiers.
pub fn find_executable(bundle_id: &str) -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    let copies = crate::macos::apps::executables(bundle_id);
    #[cfg(not(target_os = "macos"))]
    let copies = Vec::new();
    let found = best_copy(&copies);
    log::debug!("Copies of {bundle_id:?}: {copies:?}, chosen: {found:?}");
    found.map(Path::to_path_buf)
}

/// This application's own executable, for the commands given to other tools. `None` when it runs from
/// a place that does not last.
pub fn own_executable() -> Option<PathBuf> {
    std::env::current_exe().ok().filter(|path| is_lasting(path))
}

/// The copies come in order of preference.
fn best_copy(copies: &[PathBuf]) -> Option<&Path> {
    copies.iter().map(PathBuf::as_path).find(|copy| is_lasting(copy))
}

/// macOS runs an application just downloaded from a random folder (App Translocation), gone at the
/// next start, and Launch Services still lists the copies in the Trash.
fn is_lasting(path: &Path) -> bool {
    !path.iter().any(|folder| folder == "AppTranslocation" || folder == ".Trash" || folder == ".Trashes")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_copy_that_lasts_is_chosen() {
        let translocated =
            PathBuf::from("/private/var/folders/x/T/AppTranslocation/1A2B/d/Tool.app/Contents/MacOS/tool");
        let trashed = PathBuf::from("/Users/someone/.Trash/Tool.app/Contents/MacOS/tool");
        let installed = PathBuf::from("/Applications/My tools/Tool.app/Contents/MacOS/tool");
        let other = PathBuf::from("/Users/someone/Downloads/Tool.app/Contents/MacOS/tool");
        assert_eq!(
            best_copy(&[translocated.clone(), trashed.clone(), installed.clone(), other]),
            Some(installed.as_path())
        );
        assert_eq!(best_copy(&[translocated, trashed]), None);
    }
}
