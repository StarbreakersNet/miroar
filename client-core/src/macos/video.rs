//! A host's video on macOS: VideoToolbox decoder, then the stream window's [`Display`].
//!
//! `submit` comes from the receive thread, which also carries the sound: it only queues the frame
//! for the decode thread, since VideoToolbox can hold a call while its queue is full.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender, TrySendError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use miroar_protocol::fec::CompleteFrame;
use miroar_protocol::video::{SourceColor, VideoFormat};

use super::decoder::{DecodeCounts, Decoder};
use super::display::Display;
use super::main_thread::OnMain;
use super::render::{Device, Output};
use super::window::StreamWindow;
use crate::platform::{self, FrameTimes, OutputCounts, OutputError, VideoOutput, WindowOptions};
use crate::stats::{StreamFormat, StreamStats};

/// Frames waiting for the decoder (66 ms at 120 fps): beyond that, it is stuck and frames are dropped.
const DECODE_QUEUE: usize = 8;
/// A decoder call longer than this held the frames behind it.
const SLOW_DECODE_CALL: Duration = Duration::from_millis(20);
const SLOW_DECODE_REPORT_INTERVAL: Duration = Duration::from_secs(10);

pub struct MacVideo {
    /// Dropped first: the window closes without waiting for the frames still in the decoder.
    display: Display,
    decoding: DecodeThread,
    counts: DecodeCounts,
}

impl MacVideo {
    /// Shows the stream in `window`, opened by [`MacView`](super::view::MacView).
    pub fn open(
        window: Arc<OnMain<StreamWindow>>,
        device: &Device,
        format: &VideoFormat,
        color: Option<&SourceColor>,
        options: &WindowOptions,
        is_closed: Arc<AtomicBool>,
    ) -> Result<Self, OutputError> {
        log::info!("Opening the host's stream: {options:?}");
        let output = Output::of(format, options.hdr_peak_nits());
        let stream =
            StreamFormat::Host { format: *format, color: color.copied(), hdr_peak_nits: options.hdr_peak_nits() };
        let display = Display::open(window, device, output, stream, is_closed)?;
        let decoder = Decoder::new(format, display.slot());
        let counts = decoder.counts();
        Ok(Self { display, decoding: DecodeThread::spawn(decoder)?, counts })
    }
}

impl VideoOutput for MacVideo {
    fn submit(&mut self, frame: CompleteFrame, times: FrameTimes) -> Result<(), OutputError> {
        self.display.frame_received();
        self.decoding.submit(frame, times)
    }

    fn take_counts(&mut self) -> Option<OutputCounts> {
        let (decoded, decode_ms) = self.counts.take();
        Some(OutputCounts { decoded, decode_ms, ..self.display.take_counts() })
    }

    fn show_stats(&mut self, stats: &StreamStats) {
        self.display.show_stats(stats);
    }

    fn is_closed(&self) -> bool {
        self.display.is_closed()
    }

    fn audio_started(&mut self) {
        self.display.audio_started();
    }
}

/// The decoder on its own thread. A failure it meets is reported by the next `submit`.
struct DecodeThread {
    frames: Option<SyncSender<(CompleteFrame, FrameTimes)>>,
    needs_keyframe: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl DecodeThread {
    fn spawn(decoder: Decoder) -> Result<Self, OutputError> {
        let (frames, queue) = mpsc::sync_channel(DECODE_QUEUE);
        let needs_keyframe = Arc::new(AtomicBool::new(false));
        let flag = needs_keyframe.clone();
        let handle = thread::Builder::new()
            .name("miroar-decode".to_owned())
            .spawn(move || decode_loop(decoder, &queue, &flag))
            .map_err(|error| OutputError::Failed(format!("decode thread: {error}")))?;
        Ok(Self { frames: Some(frames), needs_keyframe, handle: Some(handle) })
    }

    fn submit(&self, frame: CompleteFrame, times: FrameTimes) -> Result<(), OutputError> {
        let is_keyframe = frame.is_keyframe;
        let has_failed = self.needs_keyframe.swap(false, Ordering::AcqRel) && !is_keyframe;
        let frames = self.frames.as_ref().ok_or_else(|| OutputError::Failed("decoder stopped".to_owned()))?;
        match frames.try_send((frame, times)) {
            Ok(()) if has_failed => Err(OutputError::NeedKeyframe),
            Ok(()) => Ok(()),
            Err(TrySendError::Full((frame, _))) => {
                log::warn!("Decoder {DECODE_QUEUE} frames behind: frame {} dropped", frame.frame_index);
                Err(OutputError::NeedKeyframe)
            }
            Err(TrySendError::Disconnected(_)) => Err(OutputError::Failed("decoder stopped".to_owned())),
        }
    }
}

impl Drop for DecodeThread {
    fn drop(&mut self) {
        self.frames = None;
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

/// After a failure, frames wait for a keyframe here too: the receive thread hears of it one frame late.
fn decode_loop(mut decoder: Decoder, queue: &Receiver<(CompleteFrame, FrameTimes)>, needs_keyframe: &AtomicBool) {
    platform::raise_thread_priority();
    let mut is_waiting_keyframe = false;
    let mut slow_calls = SlowCalls::new(Instant::now());
    for (frame, times) in queue {
        if is_waiting_keyframe && !frame.is_keyframe {
            continue;
        }
        let start = Instant::now();
        let result = decoder.decode(&frame, times);
        slow_calls.record(start, Instant::now());
        is_waiting_keyframe = false;
        match result {
            Ok(()) => {}
            Err(OutputError::NeedKeyframe) => {
                is_waiting_keyframe = true;
                needs_keyframe.store(true, Ordering::Release);
            }
            Err(OutputError::Failed(detail)) => log::warn!("Frame {}: {detail}", frame.frame_index),
        }
    }
}

/// Logs, at most once per [`SLOW_DECODE_REPORT_INTERVAL`], the decoder calls that held the frames behind them.
struct SlowCalls {
    since: Instant,
    count: u32,
    longest: Duration,
}

impl SlowCalls {
    fn new(now: Instant) -> Self {
        Self { since: now, count: 0, longest: Duration::ZERO }
    }

    fn record(&mut self, start: Instant, end: Instant) {
        let length = end.duration_since(start);
        if length >= SLOW_DECODE_CALL {
            self.count += 1;
            self.longest = self.longest.max(length);
        }
        if end.duration_since(self.since) >= SLOW_DECODE_REPORT_INTERVAL {
            if self.count > 0 {
                log::info!(
                    "VideoToolbox held {} frames for over {} ms before taking them over the last {}s, up to {:.1} ms",
                    self.count,
                    SLOW_DECODE_CALL.as_millis(),
                    SLOW_DECODE_REPORT_INTERVAL.as_secs(),
                    self.longest.as_secs_f64() * 1000.0
                );
            }
            *self = Self::new(end);
        }
    }
}
