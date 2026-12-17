//! Colors on the console: only when stderr is a terminal and `NO_COLOR` is not set
//! (https://no-color.org). Files and pipes always get plain text.

use std::io::IsTerminal;

pub fn is_color_enabled() -> bool {
    let is_wanted = std::env::var_os("NO_COLOR").is_none_or(|value| value.is_empty());
    is_wanted && std::io::stderr().is_terminal() && enable_escape_codes()
}

/// The classic Windows console shows ANSI codes as text until asked to interpret them.
#[cfg(windows)]
fn enable_escape_codes() -> bool {
    use windows_sys::Win32::System::Console::{
        ENABLE_VIRTUAL_TERMINAL_PROCESSING, GetConsoleMode, GetStdHandle, STD_ERROR_HANDLE, SetConsoleMode,
    };
    let mut mode = 0;
    // SAFETY: the handle comes from GetStdHandle and `mode` outlives the calls; an invalid
    // or redirected handle only makes GetConsoleMode fail.
    unsafe {
        let handle = GetStdHandle(STD_ERROR_HANDLE);
        GetConsoleMode(handle, &mut mode) != 0
            && (mode & ENABLE_VIRTUAL_TERMINAL_PROCESSING != 0
                || SetConsoleMode(handle, mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING) != 0)
    }
}

#[cfg(not(windows))]
fn enable_escape_codes() -> bool {
    true
}
