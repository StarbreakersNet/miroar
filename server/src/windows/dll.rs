//! DLL du pilote NVIDIA chargées à l'exécution : sans carte NVIDIA, le serveur démarre quand même (mire de test).

use std::mem;

use windows::Win32::Foundation::{FreeLibrary, HMODULE};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows::core::{HSTRING, PCSTR};

pub struct Library {
    module: HMODULE,
    name: &'static str,
}

// SAFETY: un HMODULE est valable dans tout le processus, quel que soit le fil qui s'en sert.
unsafe impl Send for Library {}

impl Library {
    /// Cherche seulement dans System32, où le pilote NVIDIA installe ses DLL : jamais à côté de l'exécutable.
    pub fn load(name: &'static str) -> Result<Self, String> {
        // SAFETY: les DLL chargées ici sont celles du pilote, sans contrainte d'initialisation.
        let module = unsafe { LoadLibraryExW(&HSTRING::from(name), None, LOAD_LIBRARY_SEARCH_SYSTEM32) }
            .map_err(|error| format!("{name} introuvable (pilote NVIDIA absent ?) : {error}"))?;
        Ok(Self { module, name })
    }

    /// # Safety
    ///
    /// `T` est le type exact (pointeur de fonction) du symbole ; `symbol` se termine par `\0`.
    pub unsafe fn symbol<T: Copy>(&self, symbol: &'static str) -> Result<T, String> {
        const { assert!(mem::size_of::<T>() == mem::size_of::<usize>()) };
        debug_assert!(symbol.ends_with('\0'));
        // SAFETY: `symbol` est une chaîne C terminée par `\0`, `module` reste chargé tant que `self` vit.
        let address = unsafe { GetProcAddress(self.module, PCSTR(symbol.as_ptr())) };
        let address = address.ok_or_else(|| format!("{} : {} absent", self.name, symbol.trim_end_matches('\0')))?;
        // SAFETY: l'appelant garantit que `T` est le type de ce symbole ; les tailles sont égales.
        Ok(unsafe { mem::transmute_copy(&address) })
    }
}

impl Drop for Library {
    fn drop(&mut self) {
        // SAFETY: `module` vient de LoadLibraryExW ; plus aucun pointeur de fonction n'est utilisé après.
        if let Err(error) = unsafe { FreeLibrary(self.module) } {
            log::warn!("libération de {:?} : {error}", self.name);
        }
    }
}
