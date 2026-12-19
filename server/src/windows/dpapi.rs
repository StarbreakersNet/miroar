//! Pairing secrets sealed with DPAPI, on this computer only: for this Windows user, or, for the
//! host started with Windows, for the computer, whose files only the system and administrators read.

use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::Win32::Security::Cryptography::{
    CRYPT_INTEGER_BLOB, CRYPTPROTECT_LOCAL_MACHINE, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
};
use windows::core::PCWSTR;

use crate::store::Sealing;

/// Opening needs no scope: the sealed data says which one it was sealed for.
pub fn protect(data: &[u8], sealing: Sealing) -> windows::core::Result<Vec<u8>> {
    let input = blob(data);
    let mut output = CRYPT_INTEGER_BLOB::default();
    let flags = match sealing {
        Sealing::User => CRYPTPROTECT_UI_FORBIDDEN,
        Sealing::Machine => CRYPTPROTECT_UI_FORBIDDEN | CRYPTPROTECT_LOCAL_MACHINE,
    };
    // SAFETY: `input` points to `data`, alive during the call; `output` receives a LocalAlloc buffer.
    unsafe { CryptProtectData(&input, PCWSTR::null(), None, None, None, flags, &mut output)? };
    Ok(take(output))
}

pub fn unprotect(data: &[u8]) -> windows::core::Result<Vec<u8>> {
    let input = blob(data);
    let mut output = CRYPT_INTEGER_BLOB::default();
    // SAFETY: as in `protect`.
    unsafe { CryptUnprotectData(&input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut output)? };
    Ok(take(output))
}

fn blob(data: &[u8]) -> CRYPT_INTEGER_BLOB {
    CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr().cast_mut() }
}

/// Copies the buffer DPAPI allocated, then frees it.
fn take(output: CRYPT_INTEGER_BLOB) -> Vec<u8> {
    if output.pbData.is_null() {
        return Vec::new();
    }
    // SAFETY: DPAPI wrote `cbData` bytes at `pbData`.
    let data = unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize) }.to_vec();
    // SAFETY: `pbData` was allocated by DPAPI with LocalAlloc and is not used afterwards.
    unsafe { LocalFree(Some(HLOCAL(output.pbData.cast()))) };
    data
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        for sealing in [Sealing::User, Sealing::Machine] {
            let sealed = protect(&[7; 32], sealing).unwrap();
            assert_ne!(sealed, [7; 32]);
            assert_eq!(unprotect(&sealed).unwrap(), [7; 32]);
        }
    }
}
