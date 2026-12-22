//! The host started with Windows runs as the system, from the sign-in screen on: Windows shows
//! that screen, UAC prompts and the lock screen on the secure desktop, which DXGI only duplicates
//! for a thread attached to it. Each capturing thread moves to the desktop shown before duplicating.

use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::Foundation::{GENERIC_ALL, HANDLE};
use windows::Win32::System::StationsAndDesktops::{
    CloseDesktop, DESKTOP_ACCESS_FLAGS, DESKTOP_CONTROL_FLAGS, DESKTOP_READOBJECTS, GetUserObjectInformationW,
    OpenInputDesktop, SetThreadDesktop, UOI_NAME,
};

const USER_DESKTOP: &str = "Default";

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

/// Whether the screen shows the user's own desktop rather than the secure one, whose windows are not listed.
pub fn is_user_desktop_shown() -> bool {
    let mut name = [0u16; 32];
    // SAFETY: no pointer is passed; the handle is closed below.
    let Ok(desktop) = (unsafe { OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_READOBJECTS) }) else {
        return false;
    };
    // SAFETY: `name` is writable for the size given, during the call.
    let read = unsafe {
        GetUserObjectInformationW(
            HANDLE(desktop.0),
            UOI_NAME,
            Some(name.as_mut_ptr().cast()),
            size_of_val(&name) as u32,
            None,
        )
    };
    // SAFETY: opened above, and attached to no thread.
    let _ = unsafe { CloseDesktop(desktop) };
    let name = name.split(|unit| *unit == 0).next().unwrap_or_default();
    read.is_ok() && String::from_utf16_lossy(name).eq_ignore_ascii_case(USER_DESKTOP)
}
