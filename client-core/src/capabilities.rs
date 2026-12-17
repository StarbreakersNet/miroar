//! Decoder capabilities of this machine, sent to the server for format negotiation.

use miroar_protocol::capabilities::DecoderCapabilities;
use miroar_protocol::video::{BitDepth, ChromaSampling, Resolution};

#[cfg(target_os = "macos")]
pub fn detect() -> DecoderCapabilities {
    crate::macos::decoder_capabilities()
}

/// Without a native decoder, the null platform accepts everything: useful for end-to-end tests.
#[cfg(not(target_os = "macos"))]
pub fn detect() -> DecoderCapabilities {
    unlimited()
}

pub fn unlimited() -> DecoderCapabilities {
    DecoderCapabilities {
        max_resolution: Resolution { width: 8192, height: 4320 },
        max_fps: 240,
        max_pixel_rate: 8192 * 4320 * 240,
        max_chroma: ChromaSampling::Yuv444,
        max_bit_depth: BitDepth::Ten,
        hdr: true,
    }
}
