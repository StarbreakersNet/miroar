//! Start at sign-in: the `Run` entry of the current user, read the way Windows reads it.

#[cfg(windows)]
pub use windows::{enable, is_enabled, set_enabled};

#[cfg(not(windows))]
pub fn is_enabled() -> Result<bool, String> {
    Ok(false)
}

#[cfg(not(windows))]
pub fn set_enabled(_is_enabled: bool) -> Result<(), String> {
    Err("start at sign-in is only available on Windows".to_owned())
}

#[cfg(not(windows))]
pub fn enable(_exe: &std::path::Path) -> Result<(), String> {
    set_enabled(true)
}

/// Task Manager and the Startup apps settings keep their switch apart from the `Run` entry, in
/// `StartupApproved`: an odd first byte (0x03, 0x07) means turned off there. Enabled entries
/// carry 0x00, 0x02, 0x06 or 0x08, sometimes followed by a time, so only that bit counts.
#[cfg(any(windows, test))]
fn is_approved(flag: Option<&[u8]>) -> bool {
    flag.and_then(|bytes| bytes.first()).is_none_or(|first| first & 1 == 0)
}

#[cfg(any(windows, test))]
fn command_line(exe: &str, args: &[&str]) -> String {
    std::iter::once(format!("\"{exe}\"")).chain(args.iter().map(|arg| (*arg).to_owned())).collect::<Vec<_>>().join(" ")
}

#[cfg(windows)]
mod windows {
    use std::path::Path;

    use windows_registry::{CURRENT_USER, Key, LOCAL_MACHINE, Type};

    use super::{command_line, is_approved};
    use crate::host::HIDDEN_ARG;

    const RUN: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Run";
    const APPROVED: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
    /// The name 0.1.0 already registered: its entry is read and replaced, never doubled.
    const NAME: &str = "Miroar";
    const APPROVED_ON: [u8; 12] = [0x02, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    const NOT_FOUND: i32 = 0x8007_0002_u32 as i32;
    const ACCESS_DENIED: i32 = 0x8007_0005_u32 as i32;

    /// An entry for all users counts too: the first versions wrote one when started as administrator.
    pub fn is_enabled() -> Result<bool, String> {
        Ok(is_active(CURRENT_USER)? || is_active(LOCAL_MACHINE)?)
    }

    /// On: the entry starts this executable, hidden, and Windows' own switch is turned back on.
    pub fn set_enabled(is_enabled: bool) -> Result<(), String> {
        if is_enabled { enable(&std::env::current_exe().map_err(|error| error.to_string())?) } else { disable() }
    }

    fn is_active(root: &Key) -> Result<bool, String> {
        let is_registered = match root.open(RUN).and_then(|key| key.get_value(NAME)) {
            Ok(_) => true,
            Err(error) if error.code().0 == NOT_FOUND => false,
            Err(error) => return Err(format!("Run: {}", error.message())),
        };
        if !is_registered {
            return Ok(false);
        }
        match root.open(APPROVED).and_then(|key| key.get_value(NAME)) {
            Ok(flag) => Ok(is_approved(Some(&flag))),
            Err(error) if error.code().0 == NOT_FOUND => Ok(true),
            Err(error) => Err(format!("StartupApproved: {}", error.message())),
        }
    }

    /// The entry starts `exe`, hidden.
    pub fn enable(exe: &Path) -> Result<(), String> {
        let line = command_line(&exe.display().to_string(), &[HIDDEN_ARG]);
        CURRENT_USER
            .create(RUN)
            .and_then(|key| key.set_string(NAME, line))
            .map_err(|error| format!("Run: {}", error.message()))?;
        CURRENT_USER
            .create(APPROVED)
            .and_then(|key| key.set_bytes(NAME, Type::Bytes, &APPROVED_ON))
            .map_err(|error| format!("StartupApproved: {}", error.message()))?;
        remove(LOCAL_MACHINE)
    }

    fn disable() -> Result<(), String> {
        remove(CURRENT_USER)?;
        remove(LOCAL_MACHINE)
    }

    /// Without administrator rights, an entry for all users stays: `is_enabled` then still reports it.
    fn remove(root: &Key) -> Result<(), String> {
        match root.options().write().open(RUN).and_then(|key| key.remove_value(NAME)) {
            Ok(()) => Ok(()),
            Err(error) if error.code().0 == NOT_FOUND => Ok(()),
            Err(error) if error.code().0 == ACCESS_DENIED && root.as_raw() == LOCAL_MACHINE.as_raw() => Ok(()),
            Err(error) => Err(format!("Run: {}", error.message())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{command_line, is_approved};

    #[test]
    fn reads_windows_switch() {
        assert!(is_approved(None));
        assert!(is_approved(Some(&[0x02, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0])));
        assert!(is_approved(Some(&[0x06, 0, 0, 0, 0x12, 0x34, 0, 0, 0, 0, 0, 0])));
        assert!(!is_approved(Some(&[0x03, 0, 0, 0, 0x12, 0x34, 0x56, 0x78, 0, 0, 0, 0])));
        assert!(!is_approved(Some(&[0x07, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0])));
    }

    #[test]
    fn quotes_the_executable() {
        assert_eq!(
            command_line(r"C:\Program Files\Miroar\miroar.exe", &["--hidden"]),
            r#""C:\Program Files\Miroar\miroar.exe" --hidden"#
        );
    }
}
