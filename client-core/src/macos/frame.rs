//! Hands decoded frames to the render thread: only the most recent one matters.
//!
//! If rendering falls behind (hidden window, display slower than the stream), intermediate
//! frames are replaced rather than queued: latency does not grow.

use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

use miroar_protocol::layout::Layout;
use objc2_core_foundation::CFRetained;
use objc2_core_video::CVImageBuffer;

use crate::platform::FrameTimes;

/// What comes with a frame through the decoder.
pub struct FrameContext {
    pub times: FrameTimes,
    /// Where the host's windows are in it, to hide the desktop behind them.
    pub layout: Option<Layout>,
}

pub struct DecodedFrame {
    pub image: CFRetained<CVImageBuffer>,
    pub context: FrameContext,
    /// Client clock (`now_us`).
    pub decoded_us: u64,
}

// SAFETY: a CVPixelBuffer is atomically reference-counted; once decoded, it is only
// read (by the GPU), from one thread at a time.
unsafe impl Send for DecodedFrame {}

pub enum Next {
    Frame(DecodedFrame),
    /// None came in time.
    Late,
    Stopped,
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

    /// The most recent frame, as soon as there is one; waits for it at most `limit`, if any.
    pub fn next(&self, limit: Option<Duration>) -> Next {
        const POLL: Duration = Duration::from_millis(250);
        let start = Instant::now();
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            if state.is_stopped {
                return Next::Stopped;
            }
            if let Some(frame) = state.latest.take() {
                return Next::Frame(frame);
            }
            let left = limit.map_or(POLL, |limit| limit.saturating_sub(start.elapsed()));
            if left.is_zero() {
                return Next::Late;
            }
            state = self.changed.wait_timeout(state, left).unwrap_or_else(|e| e.into_inner()).0;
        }
    }
}
