//! Objets AppKit gardés hors du thread principal.
//!
//! Tauri fait tourner la boucle NSApplication sur le thread principal, et peut y arrêter une
//! session en attendant la fin du thread de réception : libérer une fenêtre par un appel
//! synchrone vers le thread principal (comme `MainThreadBound` de dispatch2) bloquerait les
//! deux. Ici, la libération part de façon asynchrone.

use std::sync::Arc;

use dispatch2::DispatchQueue;
use objc2::MainThreadMarker;

/// Valeur créée et utilisée sur le thread principal seulement, libérée là-bas.
pub struct OnMain<T: 'static>(Option<T>);

// SAFETY: la valeur n'est lue qu'avec un `MainThreadMarker` et n'est libérée que sur le thread
// principal (voir `Drop`) ; les autres threads ne font que transporter le conteneur.
unsafe impl<T: 'static> Send for OnMain<T> {}
// SAFETY: même raison, `get` exige d'être sur le thread principal.
unsafe impl<T: 'static> Sync for OnMain<T> {}

impl<T: 'static> OnMain<T> {
    pub fn new(value: T, _mtm: MainThreadMarker) -> Self {
        Self(Some(value))
    }

    pub fn get(&self, _mtm: MainThreadMarker) -> &T {
        self.0.as_ref().expect("la valeur n'est retirée que par Drop")
    }

    /// Exécute `work` plus tard sur le thread principal, si la valeur vit encore.
    pub fn run_later(this: &Arc<Self>, work: impl FnOnce(&T) + Send + 'static) {
        let this = this.clone();
        DispatchQueue::main().exec_async(move || {
            // SAFETY: la file principale de GCD s'exécute sur le thread principal.
            let mtm = unsafe { MainThreadMarker::new_unchecked() };
            work(this.get(mtm));
        });
    }
}

impl<T: 'static> Drop for OnMain<T> {
    fn drop(&mut self) {
        let Some(value) = self.0.take() else {
            return;
        };
        if MainThreadMarker::new().is_some() {
            drop(value);
        } else {
            let value = Self(Some(value));
            DispatchQueue::main().exec_async(move || drop(value));
        }
    }
}
