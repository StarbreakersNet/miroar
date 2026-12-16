//! Capacités du décodeur de cette machine, envoyées au serveur pour la négociation du format.

use miroar_protocol::capabilities::DecoderCapabilities;
#[cfg(target_os = "macos")]
use miroar_protocol::video::{BitDepth, ChromaSampling, Resolution};

/// Valeurs prudentes en attendant la vraie détection (étape 2 : `VTIsHardwareDecodeSupported`,
/// puis une session de décodage d'essai), à mesurer sur un Mac mini M4.
#[cfg(target_os = "macos")]
pub fn detect() -> DecoderCapabilities {
    DecoderCapabilities {
        max_resolution: Resolution { width: 8192, height: 4320 },
        max_fps: 240,
        max_pixel_rate: 3840 * 2160 * 165,
        max_chroma: ChromaSampling::Yuv444,
        max_bit_depth: BitDepth::Ten,
        hdr: true,
    }
}

#[cfg(not(target_os = "macos"))]
pub fn detect() -> DecoderCapabilities {
    use miroar_protocol::video::{BitDepth, ChromaSampling, Resolution};

    DecoderCapabilities {
        max_resolution: Resolution { width: 1920, height: 1080 },
        max_fps: 60,
        max_pixel_rate: 1920 * 1080 * 60,
        max_chroma: ChromaSampling::Yuv420,
        max_bit_depth: BitDepth::Eight,
        hdr: false,
    }
}
