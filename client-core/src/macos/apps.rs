//! Copies of an application, by bundle identifier.

use std::path::PathBuf;

use objc2_app_kit::{NSRunningApplication, NSWorkspace};
use objc2_foundation::{NSBundle, NSString, NSURL};

/// The executables of the running copies, then of those Launch Services knows, its default one first.
pub fn executables(bundle_id: &str) -> Vec<PathBuf> {
    let bundle_id = NSString::from_str(bundle_id);
    let running = NSRunningApplication::runningApplicationsWithBundleIdentifier(&bundle_id);
    let running = running.iter().filter_map(|app| path(&*app.executableURL()?));
    let known = NSWorkspace::sharedWorkspace().URLsForApplicationsWithBundleIdentifier(&bundle_id);
    let known = known.iter().filter_map(|url| path(&*NSBundle::bundleWithURL(&url)?.executableURL()?));
    running.chain(known).filter(|executable| executable.is_file()).collect()
}

fn path(url: &NSURL) -> Option<PathBuf> {
    url.path().map(|path| PathBuf::from(path.to_string()))
}
