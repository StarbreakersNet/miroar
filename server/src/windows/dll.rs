//! NVIDIA driver DLLs loaded at runtime: without an NVIDIA GPU, the server still starts (test pattern).

use std::mem;

use windows::Win32::Foundation::{FreeLibrary, HMODULE};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows::core::{HSTRING, PCSTR};

pub struct Library {
    module: HMODULE,
    name: &'static str,
}

// SAFETY: an HMODULE is valid in the whole process, whatever thread uses it.
unsafe impl Send for Library {}

impl Library {
    /// Only looks in System32, where the NVIDIA driver installs its DLLs: never next to the executable.
    pub fn load(name: &'static str) -> Result<Self, String> {
        // SAFETY: the DLLs loaded here are the driver's, with no initialization constraint.
        let module = unsafe { LoadLibraryExW(&HSTRING::from(name), None, LOAD_LIBRARY_SEARCH_SYSTEM32) }
            .map_err(|error| format!("{name} not found (NVIDIA driver missing?): {error}"))?;
        Ok(Self { module, name })
    }

    /// # Safety
    ///
    /// `T` is the exact type (function pointer) of the symbol; `symbol` ends with `\0`.
    pub unsafe fn symbol<T: Copy>(&self, symbol: &'static str) -> Result<T, String> {
        const { assert!(mem::size_of::<T>() == mem::size_of::<usize>()) };
        debug_assert!(symbol.ends_with('\0'));
        // SAFETY: `symbol` is a `\0`-terminated C string, `module` stays loaded while `self` lives.
        let address = unsafe { GetProcAddress(self.module, PCSTR(symbol.as_ptr())) };
        let address = address.ok_or_else(|| format!("{}: {} missing", self.name, symbol.trim_end_matches('\0')))?;
        // SAFETY: the caller guarantees that `T` is this symbol's type; the sizes are equal.
        Ok(unsafe { mem::transmute_copy(&address) })
    }
}

impl Drop for Library {
    fn drop(&mut self) {
        // SAFETY: `module` comes from LoadLibraryExW; no function pointer is used afterwards.
        if let Err(error) = unsafe { FreeLibrary(self.module) } {
            log::warn!("Cannot unload {:?}: {error}", self.name);
        }
    }
}
