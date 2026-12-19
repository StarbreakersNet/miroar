//! Who may read the host's files in `%ProgramData%\Miroar`, written as SDDL: the system (`SY`) and
//! administrators (`BA`) only, except what users signed in on the screen (`IU`) may read.

use std::path::Path;

use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1, SE_FILE_OBJECT, SetNamedSecurityInfoW,
};
use windows::Win32::Security::{
    ACL, DACL_SECURITY_INFORMATION, GetSecurityDescriptorDacl, PROTECTED_DACL_SECURITY_INFORMATION,
    PSECURITY_DESCRIPTOR,
};
use windows::core::{BOOL, HSTRING};

pub const PRIVATE_DIR: &str = "D:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)";
pub const SHARED_DIR: &str = "D:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;FR;;;IU)";
const SHARED_FILE: &str = "D:P(A;;FA;;;SY)(A;;FA;;;BA)(A;;FR;;;IU)";

/// The window, which runs as the signed-in user, reads this file (the agent's address and token).
pub fn share_with_users(path: &Path) -> Result<(), String> {
    restrict(path, SHARED_FILE)
}

/// Replaces the permissions of `path`, without inheriting those of its parent; a folder passes
/// them on to what it contains.
pub fn restrict(path: &Path, sddl: &str) -> Result<(), String> {
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    // SAFETY: `sddl` is a valid string during the call; `descriptor` receives a LocalAlloc buffer.
    unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            &HSTRING::from(sddl),
            SDDL_REVISION_1,
            &mut descriptor,
            None,
        )
    }
    .map_err(|error| format!("{sddl}: {error}"))?;
    let result = apply(path, descriptor);
    // SAFETY: the descriptor was allocated by the conversion above and is no longer used.
    unsafe { LocalFree(Some(HLOCAL(descriptor.0))) };
    result
}

fn apply(path: &Path, descriptor: PSECURITY_DESCRIPTOR) -> Result<(), String> {
    let (mut is_present, mut is_defaulted) = (BOOL(0), BOOL(0));
    let mut dacl: *mut ACL = std::ptr::null_mut();
    // SAFETY: `descriptor` is valid; the outputs live during the call; `dacl` points into `descriptor`.
    unsafe { GetSecurityDescriptorDacl(descriptor, &mut is_present, &mut dacl, &mut is_defaulted) }
        .map_err(|error| error.to_string())?;
    let information = DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION;
    // SAFETY: `dacl` stays valid while `descriptor` is alive, which the caller guarantees.
    let status = unsafe {
        SetNamedSecurityInfoW(&HSTRING::from(path), SE_FILE_OBJECT, information, None, None, Some(dacl), None)
    };
    status.ok().map_err(|error| format!("{}: {error}", path.display()))
}
