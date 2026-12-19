//! Runs this executable again as administrator, through the UAC prompt, and waits for it.

use std::ffi::OsStr;

use windows::Win32::Foundation::{CloseHandle, ERROR_CANCELLED};
use windows::Win32::System::Threading::{GetExitCodeProcess, INFINITE, WaitForSingleObject};
use windows::Win32::UI::Shell::{SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;
use windows::core::{HSTRING, PCWSTR, w};

#[derive(Debug, PartialEq, Eq)]
pub enum ElevationError {
    /// The user said no in the UAC prompt.
    Cancelled,
    Failed(String),
}

/// `parameters`: the command line after the executable, quoted already. Returns the exit code.
pub fn run_elevated(parameters: &OsStr) -> Result<u32, ElevationError> {
    let exe = std::env::current_exe().map_err(|error| ElevationError::Failed(error.to_string()))?;
    let (file, parameters) = (HSTRING::from(exe.as_os_str()), HSTRING::from(parameters));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(parameters.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    // SAFETY: `info` and the strings it points to live during the call.
    if let Err(error) = unsafe { ShellExecuteExW(&mut info) } {
        return Err(if error.code() == ERROR_CANCELLED.to_hresult() {
            ElevationError::Cancelled
        } else {
            ElevationError::Failed(error.to_string())
        });
    }
    let process = info.hProcess;
    let mut code = 0;
    // SAFETY: SEE_MASK_NOCLOSEPROCESS gave us the process handle, closed once its exit code is read.
    let result = unsafe {
        WaitForSingleObject(process, INFINITE);
        let result = GetExitCodeProcess(process, &mut code);
        let _ = CloseHandle(process);
        result
    };
    result.map(|()| code).map_err(|error| ElevationError::Failed(error.to_string()))
}
