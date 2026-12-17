//! Passage des images décodées au thread de rendu : seule la plus récente compte.
//!
//! Si le rendu prend du retard (fenêtre cachée, écran plus lent que le flux), les images
//! intermédiaires sont remplacées plutôt que mises en file : la latence n'augmente pas.

use std::sync::{Condvar, Mutex};
use std::time::Duration;

use objc2_core_foundation::CFRetained;
use objc2_core_video::CVImageBuffer;

pub struct DecodedFrame(CFRetained<CVImageBuffer>);

// SAFETY: un CVPixelBuffer est compté par référence de façon atomique ; une fois décodé, il n'est
// plus que lu (par le GPU), depuis un seul thread à la fois.
unsafe impl Send for DecodedFrame {}

impl DecodedFrame {
    pub fn new(image: CFRetained<CVImageBuffer>) -> Self {
        Self(image)
    }

    pub fn image(&self) -> &CVImageBuffer {
        &self.0
    }
}

#[derive(Default)]
struct State {
    latest: Option<DecodedFrame>,
    is_stopped: bool,
}

#[derive(Default)]
pub struct FrameSlot {
    state: Mutex<State>,
    changed: Condvar,
}

impl FrameSlot {
    pub fn put(&self, frame: DecodedFrame) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if !state.is_stopped {
            state.latest = Some(frame);
            self.changed.notify_one();
        }
    }

    pub fn stop(&self) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.is_stopped = true;
        state.latest = None;
        self.changed.notify_all();
    }

    /// L'image la plus récente, dès qu'il y en a une ; `None` une fois arrêté.
    pub fn wait(&self) -> Option<DecodedFrame> {
        const POLL: Duration = Duration::from_millis(250);
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            if state.is_stopped {
                return None;
            }
            if let Some(frame) = state.latest.take() {
                return Some(frame);
            }
            state = self.changed.wait_timeout(state, POLL).unwrap_or_else(|e| e.into_inner()).0;
        }
    }
}
