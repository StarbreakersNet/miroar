//! Hands decoded frames to the render thread: only the most recent one matters.
//!
//! If rendering falls behind (hidden window, display slower than the stream), intermediate
//! frames are replaced rather than queued: latency does not grow.

use std::sync::{Condvar, Mutex};
use std::time::Duration;

use objc2_core_foundation::CFRetained;
use objc2_core_video::CVImageBuffer;

use crate::platform::FrameTimes;

/// The primaries' weights a source used to turn RGB into YCbCr.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Matrix {
    Bt601,
    Bt709,
    Bt2020,
}

pub struct DecodedFrame {
    image: CFRetained<CVImageBuffer>,
    /// Given by the source; `None`: BT.709 in SDR, BT.2020 in HDR.
    pub matrix: Option<Matrix>,
    pub times: FrameTimes,
    /// Client clock (`now_us`).
    pub decoded_us: u64,
}

// SAFETY: a CVPixelBuffer is atomically reference-counted; once decoded, it is only
// read (by the GPU), from one thread at a time.
unsafe impl Send for DecodedFrame {}

impl DecodedFrame {
    pub fn new(image: CFRetained<CVImageBuffer>, times: FrameTimes, decoded_us: u64) -> Self {
        Self { image, matrix: None, times, decoded_us }
    }

    pub fn with_matrix(self, matrix: Option<Matrix>) -> Self {
        Self { matrix, ..self }
    }

    pub fn image(&self) -> &CVImageBuffer {
        &self.image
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

    /// The most recent frame, as soon as there is one; `None` once stopped.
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
