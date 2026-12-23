//! macOS video output: VideoToolbox decoder, Metal render thread, stream window.
//!
//! `submit` comes from the receive thread, which also carries the sound: it only queues the frame
//! for the decode thread, since VideoToolbox can hold a call while its queue is full. The renderer
//! runs on its own thread, the window on the main thread. The window's progress stays over the
//! stream until its first image is shown and its first sound has arrived.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender, TrySendError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use dispatch2::run_on_main;
use miroar_protocol::fec::CompleteFrame;
use miroar_protocol::layout::{HostWindow, Layout};
use miroar_protocol::video::{SourceColor, VideoFormat};
use objc2::rc::Retained;
use objc2_quartz_core::CAMetalLayer;

use super::decoder::{DecodeCounts, Decoder};
use super::frame::{FrameContext, FrameSlot};
use super::main_thread::OnMain;
use super::render::{Device, Look, Output, Renderer};
use super::stage::is_motion_reduced;
use super::window::StreamWindow;
use crate::platform::{self, ConnectStep, FrameTimes, OutputCounts, OutputError, VideoOutput, WindowOptions};
use crate::screen_times::ScreenTimes;
use crate::stats::{Quality, StreamFormat, StreamStats};

/// Frames waiting for the decoder (66 ms at 120 fps): beyond that, it is stuck and frames are dropped.
const DECODE_QUEUE: usize = 8;
/// A decoder call longer than this held the frames behind it.
const SLOW_DECODE_CALL: Duration = Duration::from_millis(20);
const SLOW_DECODE_REPORT_INTERVAL: Duration = Duration::from_secs(10);
/// A host may send no sound for a while: the stream shows without it after this wait.
const AUDIO_WAIT: Duration = Duration::from_secs(2);
/// Frames arrive but none can be shown (the host's test pattern): the window shows its statistics after this wait.
const IMAGE_WAIT: Duration = Duration::from_secs(5);

pub struct MacVideo {
    decoding: DecodeThread,
    counts: DecodeCounts,
    slot: Arc<FrameSlot>,
    renderer: Option<JoinHandle<()>>,
    window: Arc<OnMain<StreamWindow>>,
    is_closed: Arc<AtomicBool>,
    /// Frames lost at the last statistics, to tell the menu whether some were lost since.
    frames_lost: u64,
    stream: StreamFormat,
    presented: Arc<AtomicU64>,
    screen_times: Arc<ScreenTimes>,
    display_hz: Option<u32>,
    progress: Progress,
    /// Those the window knows, to tell which part of it takes the pointer.
    windows: Option<Vec<HostWindow>>,
}

/// What the window waits for before leaving its progress for the stream.
#[derive(Default)]
struct Progress {
    is_shown: bool,
    has_audio: bool,
    first_frame: Option<Instant>,
    first_image: Option<Instant>,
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
        let output = Output::of(format, options.hdr_peak_nits());
        let attached = {
            let (window, device) = (window.clone(), device.clone());
            run_on_main(move |mtm| {
                let window = window.get(mtm);
                Attached {
                    layer: window.attach(output, &device),
                    display_hz: window.display_hz,
                    is_motion_reduced: is_motion_reduced(),
                }
            })
        };
        let presented = Arc::new(AtomicU64::new(0));
        let display_hz = attached.display_hz;
        let screen_times = Arc::new(ScreenTimes::new(display_hz));
        let look = Look { has_shadows: options.has_outline, is_motion_reduced: attached.is_motion_reduced };
        let renderer = Renderer::new(device, attached.layer, output, look, presented.clone(), screen_times.clone())?;
        let slot = Arc::new(FrameSlot::default());
        let render_slot = slot.clone();
        let renderer = thread::Builder::new()
            .name("miroar-render".to_owned())
            .spawn(move || renderer.run(&render_slot))
            .map_err(|error| OutputError::Failed(format!("render thread: {error}")))?;
        log::info!("Stream window opened: {options:?}, {output:?}");
        let decoder = Decoder::new(format, slot.clone());
        let counts = decoder.counts();
        Ok(Self {
            decoding: DecodeThread::spawn(decoder)?,
            counts,
            slot,
            renderer: Some(renderer),
            window,
            is_closed,
            frames_lost: 0,
            stream: StreamFormat {
                format: *format,
                color: color.copied(),
                hdr_peak_nits: options.hdr_peak_nits(),
                crop_side: 0,
            },
            presented,
            screen_times,
            display_hz,
            progress: Progress { is_shown: true, ..Progress::default() },
            windows: None,
        })
    }

    fn follow_windows(&mut self, layout: Option<&Layout>) {
        let windows = layout.map(|layout| &layout.windows);
        if windows != self.windows.as_ref() {
            self.windows = windows.cloned();
            let windows = self.windows.clone();
            OnMain::run_later(&self.window, move |window| window.show_host_windows(windows));
        }
    }

    /// Called with each frame, sound and statistics: the progress leaves once the stream plays.
    fn follow_progress(&mut self, has_frame: bool) {
        if !self.progress.is_shown {
            return;
        }
        if has_frame && self.progress.first_frame.is_none() {
            self.progress.first_frame = Some(Instant::now());
        }
        let has_waited_image = self.progress.first_frame.is_some_and(|first_frame| first_frame.elapsed() >= IMAGE_WAIT);
        if has_waited_image && self.presented.load(Ordering::Relaxed) == 0 && self.progress.first_image.is_none() {
            log::info!("No image shown after {} s of frames: leaving the progress", IMAGE_WAIT.as_secs());
            self.progress.is_shown = false;
            return OnMain::run_later(&self.window, StreamWindow::hide_loader);
        }
        if self.progress.first_image.is_none() && self.presented.load(Ordering::Relaxed) > 0 {
            self.progress.first_image = Some(Instant::now());
            if !self.progress.has_audio {
                OnMain::run_later(&self.window, |window| window.show_step(ConnectStep::Audio));
            }
        }
        let Some(first_image) = self.progress.first_image else {
            return;
        };
        let has_waited = first_image.elapsed() >= AUDIO_WAIT;
        if self.progress.has_audio || has_waited {
            if !self.progress.has_audio {
                log::info!("No sound after {} s of images: showing the stream without it", AUDIO_WAIT.as_secs());
            }
            self.progress.is_shown = false;
            OnMain::run_later(&self.window, StreamWindow::hide_loader);
        }
    }
}

impl VideoOutput for MacVideo {
    fn submit(&mut self, frame: CompleteFrame, times: FrameTimes, layout: Option<Layout>) -> Result<(), OutputError> {
        self.follow_progress(true);
        self.follow_windows(layout.as_ref());
        self.decoding.submit(frame, FrameContext { times, layout })
    }

    fn take_counts(&mut self) -> Option<OutputCounts> {
        self.follow_progress(false);
        let (decoded, decode_ms) = self.counts.take();
        let handed = self.presented.swap(0, Ordering::Relaxed);
        let (screen, is_display_uncertain) = self.screen_times.take();
        Some(OutputCounts {
            decoded,
            decode_ms,
            display_ms: screen.display_ms,
            total_latency_ms: screen.total_latency_ms,
            presented: if screen.shown > 0 { u64::from(screen.shown) } else { handed },
            unevenness_ms: screen.unevenness_ms,
            is_display_uncertain,
            display_hz: self.display_hz,
        })
    }

    fn show_stats(&mut self, stats: &StreamStats) {
        let new_losses = stats.frames_lost.saturating_sub(self.frames_lost);
        self.frames_lost = stats.frames_lost;
        let quality = Quality::of(stats.network_latency_ms, new_losses);
        let (stats, stream) = (*stats, self.stream);
        OnMain::run_later(&self.window, move |window| window.show_stats(&stats, &stream, quality));
    }

    fn is_closed(&self) -> bool {
        self.is_closed.load(Ordering::Acquire)
    }

    fn audio_started(&mut self) {
        self.progress.has_audio = true;
        self.follow_progress(false);
    }
}

impl Drop for MacVideo {
    fn drop(&mut self) {
        self.slot.stop();
        if let Some(renderer) = self.renderer.take() {
            let _ = renderer.join();
        }
        self.screen_times.finish();
        OnMain::run_later(&self.window, StreamWindow::close);
    }
}

/// The decoder on its own thread. A failure it meets is reported by the next `submit`.
struct DecodeThread {
    frames: Option<SyncSender<(CompleteFrame, FrameContext)>>,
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

    fn submit(&self, frame: CompleteFrame, context: FrameContext) -> Result<(), OutputError> {
        let is_keyframe = frame.is_keyframe;
        let has_failed = self.needs_keyframe.swap(false, Ordering::AcqRel) && !is_keyframe;
        let frames = self.frames.as_ref().ok_or_else(|| OutputError::Failed("decoder stopped".to_owned()))?;
        match frames.try_send((frame, context)) {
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
fn decode_loop(mut decoder: Decoder, queue: &Receiver<(CompleteFrame, FrameContext)>, needs_keyframe: &AtomicBool) {
    platform::raise_thread_priority();
    let mut is_waiting_keyframe = false;
    let mut slow_calls = SlowCalls::new(Instant::now());
    for (frame, context) in queue {
        if is_waiting_keyframe && !frame.is_keyframe {
            continue;
        }
        let start = Instant::now();
        let result = decoder.decode(&frame, context);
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

struct Attached {
    layer: Retained<CAMetalLayer>,
    display_hz: Option<u32>,
    is_motion_reduced: bool,
}

// SAFETY: the layer, configured on the main thread, is then only used by the render thread (see
// `Renderer`).
unsafe impl Send for Attached {}
