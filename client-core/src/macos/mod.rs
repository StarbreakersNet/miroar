//! Plateforme macOS : décodage VideoToolbox, rendu Metal dans une fenêtre native, son CoreAudio.

pub mod audio;

use miroar_protocol::capabilities::DecoderCapabilities;
use miroar_protocol::video::{BitDepth, ChromaSampling, Resolution};

/// Valeurs prudentes en attendant la détection par `VTIsHardwareDecodeSupported`.
pub fn decoder_capabilities() -> DecoderCapabilities {
    DecoderCapabilities {
        max_resolution: Resolution { width: 8192, height: 4320 },
        max_fps: 240,
        max_pixel_rate: 3840 * 2160 * 165,
        max_chroma: ChromaSampling::Yuv444,
        max_bit_depth: BitDepth::Ten,
        hdr: true,
    }
}
