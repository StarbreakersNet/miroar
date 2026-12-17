//! macOS video output: VideoToolbox decoder, Metal render thread, stream window.
//!
//! `submit` comes from the receive thread and returns as soon as the frame is handed to the decoder; the
//! renderer runs on its own thread, the window on the main thread.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread::{self, JoinHandle};

use dispatch2::run_on_main;
use miroar_protocol::fec::CompleteFrame;
use miroar_protocol::video::{SourceColor, VideoFormat};
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_quartz_core::CAMetalLayer;

use super::decoder::Decoder;
use super::frame::FrameSlot;
use super::main_thread::OnMain;
use super::render::{self, Device, Output, Renderer};
use super::window::StreamWindow;
use crate::platform::{OutputCounts, OutputError, VideoOutput, WindowOptions};
use crate::stats::{StreamStats, color_text, overlay_text};

pub struct MacVideo {
    decoder: Decoder,
    slot: Arc<FrameSlot>,
    renderer: Option<JoinHandle<()>>,
    window: Arc<OnMain<StreamWindow>>,
    is_closed: Arc<AtomicBool>,
    show_stats: bool,
    color_line: String,
    presented: Arc<AtomicU64>,
    display_hz: Option<u32>,
}

impl MacVideo {
    pub fn open(
        format: &VideoFormat,
        color: Option<&SourceColor>,
        options: &WindowOptions,
    ) -> Result<Self, OutputError> {
        let output = Output::of(format, options.hdr_peak_nits());
        let device = render::default_device()?;
        let is_closed = Arc::new(AtomicBool::new(false));
        let opened = {
            let (options, device, is_closed) = (*options, device.clone(), is_closed.clone());
            run_on_main(move |mtm| open_window(mtm, &options, output, &device, is_closed))?
        };
        let presented = Arc::new(AtomicU64::new(0));
        let display_hz = opened.display_hz;
        let renderer = Renderer::new(&device, opened.layer, output, presented.clone())?;
        let slot = Arc::new(FrameSlot::default());
        let render_slot = slot.clone();
        let renderer = thread::Builder::new()
            .name("miroar-render".to_owned())
            .spawn(move || renderer.run(&render_slot))
            .map_err(|error| OutputError::Failed(format!("render thread: {error}")))?;
        log::info!("Stream window opened: {options:?}, {output:?}");
        Ok(Self {
            decoder: Decoder::new(format, slot.clone()),
            slot,
            renderer: Some(renderer),
            window: Arc::new(opened.window),
            is_closed,
            show_stats: options.show_stats,
            color_line: color_text(format, color, options.hdr_peak_nits()),
            presented,
            display_hz,
        })
    }
}

impl VideoOutput for MacVideo {
    fn submit(&mut self, frame: &CompleteFrame) -> Result<(), OutputError> {
        self.decoder.decode(frame)
    }

    fn take_counts(&mut self) -> Option<OutputCounts> {
        let (decoded, decode_ms) = self.decoder.take_counts();
        let presented = self.presented.swap(0, Ordering::Relaxed);
        Some(OutputCounts { decoded, decode_ms, presented, display_hz: self.display_hz })
    }

    fn show_stats(&mut self, stats: &StreamStats) {
        if self.show_stats {
            let text = format!("{}\n{}", overlay_text(stats), self.color_line);
            OnMain::run_later(&self.window, move |window| window.show_stats(&text));
        }
    }

    fn is_closed(&self) -> bool {
        self.is_closed.load(Ordering::Acquire)
    }
}

impl Drop for MacVideo {
    fn drop(&mut self) {
        self.slot.stop();
        if let Some(renderer) = self.renderer.take() {
            let _ = renderer.join();
        }
        OnMain::run_later(&self.window, StreamWindow::close);
    }
}

struct Opened {
    window: OnMain<StreamWindow>,
    layer: Retained<CAMetalLayer>,
    display_hz: Option<u32>,
}

// SAFETY: the window stays confined to the main thread by `OnMain`; the layer, configured on
// the main thread, is then only used by the render thread (see `Renderer`).
unsafe impl Send for Opened {}

fn open_window(
    mtm: MainThreadMarker,
    options: &WindowOptions,
    output: Output,
    device: &Device,
    is_closed: Arc<AtomicBool>,
) -> Result<Opened, OutputError> {
    let (window, layer) = StreamWindow::open(mtm, options, output, device, is_closed)?;
    let display_hz = window.display_hz;
    Ok(Opened { window: OnMain::new(window, mtm), layer, display_hz })
}
