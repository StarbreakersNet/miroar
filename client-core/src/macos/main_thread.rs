//! AppKit objects kept off the main thread.
//!
//! Tauri runs the NSApplication loop on the main thread, and may stop a
//! session there while waiting for the receive thread to end: releasing a window through a
//! synchronous call to the main thread (like dispatch2's `MainThreadBound`) would block
//! both. Here, the release is sent asynchronously.

use std::sync::Arc;
use std::time::Duration;

use dispatch2::{DispatchQueue, DispatchTime};
use objc2::MainThreadMarker;

/// Value created and used on the main thread only, released there.
pub struct OnMain<T: 'static>(Option<T>);

// SAFETY: the value is only read with a `MainThreadMarker` and only released on the main
// thread (see `Drop`); other threads only carry the container.
unsafe impl<T: 'static> Send for OnMain<T> {}
// SAFETY: same reason, `get` requires being on the main thread.
unsafe impl<T: 'static> Sync for OnMain<T> {}

impl<T: 'static> OnMain<T> {
    pub fn new(value: T, _mtm: MainThreadMarker) -> Self {
        Self(Some(value))
    }

    pub fn get(&self, _mtm: MainThreadMarker) -> &T {
        self.0.as_ref().expect("the value is only taken by Drop")
    }

    /// Runs `work` later on the main thread, if the value is still alive.
    pub fn run_later(this: &Arc<Self>, work: impl FnOnce(&T) + Send + 'static) {
        let this = this.clone();
        DispatchQueue::main().exec_async(move || {
            // SAFETY: GCD's main queue runs on the main thread.
            let mtm = unsafe { MainThreadMarker::new_unchecked() };
            work(this.get(mtm));
        });
    }

    /// Runs `work` on the main thread after `delay`, if the value is still alive.
    pub fn run_after(this: &Arc<Self>, delay: Duration, work: impl FnOnce(&T) + Send + 'static) {
        let this = this.clone();
        let when = DispatchTime::try_from(delay).unwrap_or(DispatchTime::NOW);
        let _ = DispatchQueue::main().after(when, move || {
            // SAFETY: GCD's main queue runs on the main thread.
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
