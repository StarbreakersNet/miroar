//! The stream window's picture, whatever its source: a slot the source fills with frames, the
//! thread that renders them with Metal, and the statistics.
//!
//! The renderer runs on its own thread, the window on the main thread. The window's progress stays
//! over the stream until its first image is shown and its first sound has arrived.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use dispatch2::run_on_main;
use objc2::rc::Retained;
use objc2_quartz_core::CAMetalLayer;

use super::frame::FrameSlot;
use super::main_thread::OnMain;
use super::render::{Device, Output, Renderer, ScreenTimes};
use super::window::StreamWindow;
use crate::platform::{ConnectStep, OutputCounts, OutputError};
use crate::stats::{Quality, StreamFormat, StreamStats};

/// A host may send no sound for a while: the stream shows without it after this wait.
const AUDIO_WAIT: Duration = Duration::from_secs(2);
/// Frames arrive but none can be shown (the host's test pattern): the window shows its statistics after this wait.
const IMAGE_WAIT: Duration = Duration::from_secs(5);

pub struct Display {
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
}

/// What the window waits for before leaving its progress for the stream.
#[derive(Default)]
struct Progress {
    is_shown: bool,
    has_audio: bool,
    first_frame: Option<Instant>,
    first_image: Option<Instant>,
}

impl Display {
    pub fn open(
        window: Arc<OnMain<StreamWindow>>,
        device: &Device,
        output: Output,
        stream: StreamFormat,
        is_closed: Arc<AtomicBool>,
    ) -> Result<Self, OutputError> {
        let attached = {
            let (window, device) = (window.clone(), device.clone());
            run_on_main(move |mtm| {
                let window = window.get(mtm);
                Attached { layer: window.attach(output, &device), display_hz: window.display_hz }
            })
        };
        let presented = Arc::new(AtomicU64::new(0));
        let screen_times = Arc::new(ScreenTimes::default());
        let display_hz = attached.display_hz;
        let renderer = Renderer::new(device, attached.layer, output, presented.clone(), screen_times.clone())?;
        let slot = Arc::new(FrameSlot::default());
        let render_slot = slot.clone();
        let renderer = thread::Builder::new()
            .name("miroar-render".to_owned())
            .spawn(move || renderer.run(&render_slot))
            .map_err(|error| OutputError::Failed(format!("render thread: {error}")))?;
        log::info!("Stream shown in {output:?}");
        Ok(Self {
            slot,
            renderer: Some(renderer),
            window,
            is_closed,
            frames_lost: 0,
            stream,
            presented,
            screen_times,
            display_hz,
            progress: Progress { is_shown: true, ..Progress::default() },
        })
    }

    /// Where the source puts its frames.
    pub fn slot(&self) -> Arc<FrameSlot> {
        self.slot.clone()
    }

    pub fn frame_received(&mut self) {
        self.follow_progress(true);
    }

    /// The first sound arrived, or there is none to wait for.
    pub fn audio_started(&mut self) {
        self.progress.has_audio = true;
        self.follow_progress(false);
    }

    /// What was shown since the last call; the decoder's own counts are left empty.
    pub fn take_counts(&mut self) -> OutputCounts {
        self.follow_progress(false);
        let presented = self.presented.swap(0, Ordering::Relaxed);
        let (display_ms, total_latency_ms) = self.screen_times.take();
        OutputCounts { display_ms, total_latency_ms, presented, display_hz: self.display_hz, ..OutputCounts::default() }
    }

    pub fn show_stats(&mut self, stats: &StreamStats) {
        let new_losses = stats.frames_lost.saturating_sub(self.frames_lost);
        self.frames_lost = stats.frames_lost;
        let quality = match self.stream {
            StreamFormat::Host { .. } => Quality::of(stats.network_latency_ms, new_losses),
            // No connection to judge.
            StreamFormat::Capture { .. } => None,
        };
        let (stats, stream) = (*stats, self.stream);
        OnMain::run_later(&self.window, move |window| window.show_stats(&stats, &stream, quality));
    }

    pub fn is_closed(&self) -> bool {
        self.is_closed.load(Ordering::Acquire)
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

impl Drop for Display {
    fn drop(&mut self) {
        self.slot.stop();
        if let Some(renderer) = self.renderer.take() {
            let _ = renderer.join();
        }
        OnMain::run_later(&self.window, StreamWindow::close);
    }
}

struct Attached {
    layer: Retained<CAMetalLayer>,
    display_hz: Option<u32>,
}

// SAFETY: the layer, configured on the main thread, is then only used by the render thread (see
// `Renderer`).
unsafe impl Send for Attached {}
