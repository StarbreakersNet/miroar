//! What the system draws around the page of the main window, as set in `tauri.*.conf.json`.

/// The page may leave parts transparent: the system fills them with its own material.
/// Without it, they would show nothing but the desktop.
pub fn has_backdrop() -> bool {
    backdrop::is_supported()
}

/// Without a title bar, the page keeps room for the window's buttons and moves the window.
pub fn has_title_bar() -> bool {
    !cfg!(target_os = "macos")
}

#[cfg(windows)]
mod backdrop {
    use windows_registry::LOCAL_MACHINE;

    // Mica came with Windows 11
    const FIRST_BUILD: u32 = 22_000;

    pub fn is_supported() -> bool {
        LOCAL_MACHINE
            .open(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion")
            .and_then(|key| key.get_string("CurrentBuildNumber"))
            .is_ok_and(|build| build.parse::<u32>().is_ok_and(|build| build >= FIRST_BUILD))
    }
}

#[cfg(not(windows))]
mod backdrop {
    pub fn is_supported() -> bool {
        cfg!(target_os = "macos")
    }
}
