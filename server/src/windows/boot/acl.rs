//! Who may read the host's files in `%ProgramData%\Miroar`, written as SDDL: the system (`SY`) and
//! administrators (`BA`) only, except what users signed in on the screen (`IU`) may read.
//! Administrators own them: an owner can always change the permissions.

use std::fs;
use std::os::windows::fs::MetadataExt;
use std::path::Path;

use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, GetNamedSecurityInfoW, SDDL_REVISION_1, SE_FILE_OBJECT,
    SetNamedSecurityInfoW,
};
use windows::Win32::Security::{
    ACL, DACL_SECURITY_INFORMATION, GetSecurityDescriptorDacl, GetSecurityDescriptorOwner, IsWellKnownSid,
    OWNER_SECURITY_INFORMATION, PROTECTED_DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID, SECURITY_ATTRIBUTES,
    WinBuiltinAdministratorsSid, WinLocalSystemSid,
};
use windows::Win32::Storage::FileSystem::{CreateDirectoryW, FILE_ATTRIBUTE_REPARSE_POINT};
use windows::core::{BOOL, HSTRING};

pub const PRIVATE_DIR: &str = "O:BAD:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)";
pub const SHARED_DIR: &str = "O:BAD:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;FR;;;IU)";
const SHARED_FILE: &str = "O:BAD:P(A;;FA;;;SY)(A;;FA;;;BA)(A;;FR;;;IU)";

/// The window, which runs as the signed-in user, reads this file (the agent's address and token).
pub fn share_with_users(path: &Path) -> Result<(), String> {
    restrict(path, SHARED_FILE)
}

/// Replaces the owner and the permissions of `path`, without inheriting those of its parent; a
/// folder passes the permissions on to what it contains.
pub fn restrict(path: &Path, sddl: &str) -> Result<(), String> {
    with_descriptor(sddl, |descriptor| apply(path, descriptor))
}

/// Fails if `path` exists. The folder never has other permissions, not even for a moment.
pub fn create_dir(path: &Path, sddl: &str) -> Result<(), String> {
    with_descriptor(sddl, |descriptor| {
        let attributes = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor.0,
            bInheritHandle: BOOL(0),
        };
        // SAFETY: the path, `attributes` and the descriptor it points to live during the call.
        unsafe { CreateDirectoryW(&HSTRING::from(path), Some(&attributes)) }
            .map_err(|error| format!("{}: {error}", path.display()))
    })
}

/// A real folder of the system or of administrators: any user can create folders in
/// `%ProgramData%`, or links to other folders, before Miroar does.
pub fn is_trusted_dir(path: &Path) -> bool {
    let is_link = |attributes: u32| attributes & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0;
    fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_dir() && !is_link(metadata.file_attributes()))
        && is_owned_by_administrators(path)
}

fn is_owned_by_administrators(path: &Path) -> bool {
    let mut owner = PSID::default();
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    // SAFETY: the path lives during the call; `descriptor` receives a LocalAlloc buffer that `owner` points into.
    let status = unsafe {
        GetNamedSecurityInfoW(
            &HSTRING::from(path),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION,
            Some(&mut owner),
            None,
            None,
            None,
            &mut descriptor,
        )
    };
    if let Err(error) = status.ok() {
        log::warn!("Cannot read the owner of {}: {error}", path.display());
        return false;
    }
    let is_trusted = [WinBuiltinAdministratorsSid, WinLocalSystemSid]
        .into_iter()
        // SAFETY: `owner` points into `descriptor`, freed below.
        .any(|kind| unsafe { IsWellKnownSid(owner, kind) }.as_bool());
    // SAFETY: the descriptor was allocated by the call above and is no longer used.
    unsafe { LocalFree(Some(HLOCAL(descriptor.0))) };
    is_trusted
}

fn with_descriptor(
    sddl: &str,
    use_descriptor: impl FnOnce(PSECURITY_DESCRIPTOR) -> Result<(), String>,
) -> Result<(), String> {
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
    let result = use_descriptor(descriptor);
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
    let mut owner = PSID::default();
    // SAFETY: `descriptor` is valid; the outputs live during the call; `owner` points into `descriptor`.
    unsafe { GetSecurityDescriptorOwner(descriptor, &mut owner, &mut is_defaulted) }
        .map_err(|error| error.to_string())?;
    let information = OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION;
    // SAFETY: `dacl` and `owner` stay valid while `descriptor` is alive, which the caller guarantees.
    let status = unsafe {
        SetNamedSecurityInfoW(&HSTRING::from(path), SE_FILE_OBJECT, information, Some(owner), None, Some(dacl), None)
    };
    status.ok().map_err(|error| format!("{}: {error}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Needs administrator rights, which the CI runner has.
    #[test]
    fn a_created_folder_is_trusted_and_a_link_to_it_is_not() {
        let dir = std::env::temp_dir().join(format!("miroar-acl-{}", std::process::id()));
        let link = dir.with_extension("link");
        create_dir(&dir, PRIVATE_DIR).unwrap();
        assert!(create_dir(&dir, PRIVATE_DIR).is_err());
        restrict(&dir, SHARED_DIR).unwrap();
        let is_trusted = is_trusted_dir(&dir);
        let is_link_trusted = std::os::windows::fs::symlink_dir(&dir, &link).map(|()| is_trusted_dir(&link));
        let _ = fs::remove_dir(&link);
        fs::remove_dir(&dir).unwrap();
        assert!(is_trusted);
        assert!(!is_link_trusted.unwrap());
    }
}
