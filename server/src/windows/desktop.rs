//! The host started with Windows runs as the system, from the sign-in screen on: Windows shows
//! that screen, UAC prompts and the lock screen on the secure desktop, which DXGI only duplicates
//! for a thread attached to it. Each capturing thread moves to the desktop shown before duplicating.

use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::Foundation::GENERIC_ALL;
use windows::Win32::System::StationsAndDesktops::{
    CloseDesktop, DESKTOP_ACCESS_FLAGS, DESKTOP_CONTROL_FLAGS, OpenInputDesktop, SetThreadDesktop,
};

static IS_FOLLOWING: AtomicBool = AtomicBool::new(false);

/// Only for the host started with Windows: a user's process cannot open the secure desktop.
pub fn follow_input_desktop() {
    IS_FOLLOWING.store(true, Ordering::Release);
}

/// Attaches the calling thread to the desktop shown on the screen, if asked to follow it.
pub fn attach_to_input_desktop() {
    if !IS_FOLLOWING.load(Ordering::Acquire) {
        return;
    }
    // SAFETY: no pointer is passed; the handle is checked by `?`-like matching below.
    let desktop =
        match unsafe { OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_ACCESS_FLAGS(GENERIC_ALL.0)) } {
            Ok(desktop) => desktop,
            Err(error) => return log::debug!("Cannot open the desktop shown: {error}"),
        };
    // SAFETY: `desktop` is a valid handle; the thread owns no window that would tie it to another desktop.
    if let Err(error) = unsafe { SetThreadDesktop(desktop) } {
        log::debug!("Cannot move the capture to the desktop shown: {error}");
    }
    // SAFETY: closing fails harmlessly while the thread uses the desktop, which then stays open.
    let _ = unsafe { CloseDesktop(desktop) };
}
