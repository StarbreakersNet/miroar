//! Sortie vidéo macOS : décodeur VideoToolbox, thread de rendu Metal, fenêtre du flux.
//!
//! `submit` vient du thread de réception et rend la main dès que l'image est décodée ; le
//! rendu tourne sur son propre thread, la fenêtre sur le thread principal.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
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
use crate::platform::{OutputError, VideoOutput, WindowOptions};
use crate::stats::{StreamStats, color_text, overlay_text};

pub struct MacVideo {
    decoder: Decoder,
    slot: Arc<FrameSlot>,
    renderer: Option<JoinHandle<()>>,
    window: Arc<OnMain<StreamWindow>>,
    is_closed: Arc<AtomicBool>,
    show_stats: bool,
    color_line: String,
}

impl MacVideo {
    pub fn open(
        format: &VideoFormat,
        color: Option<&SourceColor>,
        options: &WindowOptions,
    ) -> Result<Self, OutputError> {
        let output = Output::of(format, color);
        let device = render::default_device()?;
        let is_closed = Arc::new(AtomicBool::new(false));
        let opened = {
            let (options, device, is_closed) = (*options, device.clone(), is_closed.clone());
            run_on_main(move |mtm| open_window(mtm, &options, output, &device, is_closed))?
        };
        let renderer = Renderer::new(&device, opened.layer, output)?;
        let slot = Arc::new(FrameSlot::default());
        let render_slot = slot.clone();
        let renderer = thread::Builder::new()
            .name("miroar-rendu".to_owned())
            .spawn(move || renderer.run(&render_slot))
            .map_err(|error| OutputError::Failed(format!("thread de rendu : {error}")))?;
        log::info!("fenêtre du flux ouverte : {options:?}, {output:?}");
        Ok(Self {
            decoder: Decoder::new(format, slot.clone()),
            slot,
            renderer: Some(renderer),
            window: Arc::new(opened.window),
            is_closed,
            show_stats: options.show_stats,
            color_line: color_text(format, color),
        })
    }
}

impl VideoOutput for MacVideo {
    fn submit(&mut self, frame: &CompleteFrame) -> Result<(), OutputError> {
        self.decoder.decode(frame)
    }

    fn take_decode_time_ms(&mut self) -> Option<f64> {
        self.decoder.take_decode_time_ms()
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
}

// SAFETY: la fenêtre reste confinée au thread principal par `OnMain` ; le calque, configuré sur
// le thread principal, ne sert ensuite qu'au thread de rendu (voir `Renderer`).
unsafe impl Send for Opened {}

fn open_window(
    mtm: MainThreadMarker,
    options: &WindowOptions,
    output: Output,
    device: &Device,
    is_closed: Arc<AtomicBool>,
) -> Result<Opened, OutputError> {
    let (window, layer) = StreamWindow::open(mtm, options, output, device, is_closed)?;
    Ok(Opened { window: OnMain::new(window, mtm), layer })
}
