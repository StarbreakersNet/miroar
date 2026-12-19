//! macOS platform: VideoToolbox decoding, Metal rendering in a native window, CoreAudio audio.

pub mod audio;
mod decoder;
mod frame;
mod main_thread;
pub mod net;
mod render;
mod video;
mod window;

use miroar_protocol::audio::AudioFormat;
use miroar_protocol::capabilities::DecoderCapabilities;
use miroar_protocol::video::{BitDepth, ChromaSampling, Resolution, SourceColor, VideoFormat};
use objc2_core_media::kCMVideoCodecType_HEVC;
use objc2_video_toolbox::VTIsHardwareDecodeSupported;

use crate::platform::{AudioOutput, OutputError, Platform, VideoOutput, WindowOptions};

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
    fn create_video(
        &self,
        format: &VideoFormat,
        color: Option<&SourceColor>,
        window: &WindowOptions,
    ) -> Result<Box<dyn VideoOutput>, OutputError> {
        Ok(Box::new(video::MacVideo::open(format, color, window)?))
    }

    fn create_audio(&self, format: &AudioFormat) -> Result<Box<dyn AudioOutput>, OutputError> {
        audio::create_output(format)
    }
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
