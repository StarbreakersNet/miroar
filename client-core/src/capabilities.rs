//! Capacités du décodeur de cette machine, envoyées au serveur pour la négociation du format.

use miroar_protocol::capabilities::DecoderCapabilities;
use miroar_protocol::video::{BitDepth, ChromaSampling, Resolution};

#[cfg(target_os = "macos")]
pub fn detect() -> DecoderCapabilities {
    crate::macos::decoder_capabilities()
}

/// Sans décodeur natif, la plateforme nulle accepte tout : utile aux tests de bout en bout.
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
