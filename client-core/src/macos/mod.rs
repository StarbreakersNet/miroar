//! macOS platform: VideoToolbox decoding, AVFoundation capture boxes, Metal rendering in a native window,
//! CoreAudio audio.

pub(crate) mod apps;
pub mod audio;
pub(crate) mod capture;
mod decoder;
mod display;
mod frame;
mod loader;
mod main_thread;
mod menu;
pub mod net;
mod notice;
mod render;
mod stats_view;
mod surface;
mod video;
mod view;
mod window;

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use dispatch2::run_on_main;
use miroar_protocol::audio::AudioFormat;
use miroar_protocol::capabilities::DecoderCapabilities;
use miroar_protocol::video::{BitDepth, ChromaSampling, Resolution};
use objc2::MainThreadMarker;
use objc2_core_media::kCMVideoCodecType_HEVC;
use objc2_video_toolbox::VTIsHardwareDecodeSupported;

use self::main_thread::OnMain;
use self::view::MacView;
use self::window::StreamWindow;
use crate::platform::{AudioOutput, LoaderInfo, OutputError, Platform, StreamView, ViewHandler, WindowOptions};

/// The window's size when the stream's is not known yet.
const DEFAULT_SIZE: Resolution = Resolution { width: 1920, height: 1080 };

pub struct MacPlatform {
    _private: (),
}

impl MacPlatform {
    /// Fails without a Metal GPU: nothing could be shown.
    pub fn new() -> Result<Self, OutputError> {
        render::default_device()?;
        Ok(Self { _private: () })
    }
}

impl Platform for MacPlatform {
    fn open_view(
        &self,
        window: &WindowOptions,
        expected: Option<Resolution>,
        loader: LoaderInfo,
        on_action: ViewHandler,
    ) -> Result<Arc<dyn StreamView>, OutputError> {
        let device = render::default_device()?;
        let is_closed = Arc::new(AtomicBool::new(false));
        let size = expected.filter(|size| size.width > 0 && size.height > 0).unwrap_or(DEFAULT_SIZE);
        let opened = {
            let (options, is_closed) = (*window, is_closed.clone());
            run_on_main(move |mtm| {
                StreamWindow::open(mtm, &options, size, &loader, on_action, is_closed)
                    .map(|window| OnMain::new(window, mtm))
            })?
        };
        Ok(Arc::new(MacView::new(opened, device, *window, is_closed)))
    }

    fn create_audio(&self, format: &AudioFormat) -> Result<Box<dyn AudioOutput>, OutputError> {
        audio::create_output(format)
    }
}

/// Takes the stream window out of the Dock, on the main thread. `false`: there was none to take out.
pub fn restore_minimized_stream() -> bool {
    MainThreadMarker::new().is_some_and(window::restore_minimized)
}

/// The QoS class of the UI's own work: the system schedules it first, on performance cores.
pub fn raise_thread_priority() {
    // SAFETY: changes only the calling thread's QoS class; no pointer involved.
    let status = unsafe { libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_USER_INTERACTIVE, 0) };
    if status != 0 {
        log::warn!("Thread priority refused: error {status}");
    }
}

/// What this Mac's decoder can do.
///
/// Apple chips (M1 and later) decode 10-bit HEVC 4:4:4 (RExt profile) in hardware;
/// Intel Macs stop at 10-bit 4:2:0. Without a hardware HEVC decoder, software decoding
/// only keeps up with a modest stream.
pub fn decoder_capabilities() -> DecoderCapabilities {
    // SAFETY: a plain system query, without side effects.
    let is_hardware = unsafe { VTIsHardwareDecodeSupported(kCMVideoCodecType_HEVC) };
    let capabilities = match (is_hardware, cfg!(target_arch = "aarch64")) {
        (true, true) => apple_silicon(),
        (true, false) => DecoderCapabilities {
            max_resolution: Resolution { width: 4096, height: 2304 },
            max_fps: 120,
            max_pixel_rate: 3840 * 2160 * 60,
            max_chroma: ChromaSampling::Yuv420,
            max_bit_depth: BitDepth::Ten,
            hdr: true,
        },
        (false, _) => DecoderCapabilities {
            max_resolution: Resolution { width: 1920, height: 1080 },
            max_fps: 60,
            max_pixel_rate: 1920 * 1080 * 60,
            max_chroma: ChromaSampling::Yuv420,
            max_bit_depth: BitDepth::Eight,
            hdr: false,
        },
    };
    log::debug!("Hardware HEVC decoder: {is_hardware}, capabilities: {capabilities:?}");
    capabilities
}

fn apple_silicon() -> DecoderCapabilities {
    DecoderCapabilities {
        max_resolution: Resolution { width: 8192, height: 4320 },
        max_fps: 240,
        max_pixel_rate: 3840 * 2160 * 165,
        max_chroma: ChromaSampling::Yuv444,
        max_bit_depth: BitDepth::Ten,
        hdr: true,
    }
}
