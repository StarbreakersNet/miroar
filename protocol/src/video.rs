//! Format vidéo d'un flux : ce que le serveur encode et ce que le client décode.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Codec {
    Hevc,
}

/// Sous-échantillonnage de la couleur. Ordonné : `Yuv444` est le plus fidèle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChromaSampling {
    Yuv420,
    Yuv444,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum BitDepth {
    #[serde(rename = "8")]
    Eight,
    #[serde(rename = "10")]
    Ten,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Resolution {
    pub width: u32,
    pub height: u32,
}

impl Resolution {
    pub const UHD: Self = Self { width: 3840, height: 2160 };
    /// Ultra-large 32:9, deux écrans Full HD côte à côte.
    pub const DUAL_FHD: Self = Self { width: 3840, height: 1080 };

    pub const fn pixels(self) -> u64 {
        self.width as u64 * self.height as u64
    }

    pub const fn fits_in(self, other: Self) -> bool {
        self.width <= other.width && self.height <= other.height
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoFormat {
    pub resolution: Resolution,
    /// Images par seconde.
    pub fps: u16,
    pub codec: Codec,
    pub chroma: ChromaSampling,
    pub bit_depth: BitDepth,
    /// HDR10 (PQ, BT.2020) : demande 10 bits.
    pub hdr: bool,
    pub bitrate_kbps: u32,
}

/// État couleur de l'écran capturé sur l'hôte, annoncé au début du flux : le client s'en sert
/// pour caler le blanc du bureau sur le sien en HDR, et l'affiche dans ses statistiques.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceColor {
    /// Windows affiche l'écran en HDR.
    pub is_hdr_display: bool,
    /// Le bureau est capturé tel que Windows le compose en HDR, sans sa conversion en 8 bits.
    pub is_hdr_capture: bool,
    /// Blanc des applications SDR (réglage "Luminosité du contenu SDR" de Windows).
    pub sdr_white_nits: u16,
    /// Luminances de l'écran annoncées par Windows ; 0 si inconnues.
    pub max_luminance_nits: u16,
    pub max_full_frame_nits: u16,
    pub min_luminance_millinits: u32,
}

impl VideoFormat {
    /// Cible la plus haute prévue par Miroar : 4K à 165 i/s, HEVC 4:4:4 10 bits.
    pub const MAX_TARGET: Self = Self {
        resolution: Resolution::UHD,
        fps: 165,
        codec: Codec::Hevc,
        chroma: ChromaSampling::Yuv444,
        bit_depth: BitDepth::Ten,
        hdr: true,
        bitrate_kbps: 800_000,
    };

    pub const fn pixel_rate(&self) -> u64 {
        self.resolution.pixels() * self.fps as u64
    }
}

impl Default for VideoFormat {
    fn default() -> Self {
        Self {
            resolution: Resolution::DUAL_FHD,
            fps: 165,
            codec: Codec::Hevc,
            chroma: ChromaSampling::Yuv444,
            bit_depth: BitDepth::Ten,
            hdr: false,
            bitrate_kbps: 500_000,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_for_the_front() {
        let json = serde_json::to_value(VideoFormat::default()).unwrap();
        assert_eq!(
            json,
            serde_json::json!({
                "resolution": { "width": 3840, "height": 1080 },
                "fps": 165,
                "codec": "hevc",
                "chroma": "yuv444",
                "bitDepth": "10",
                "hdr": false,
                "bitrateKbps": 500000,
            })
        );
    }

    #[test]
    fn pixel_rate_of_max_target() {
        assert_eq!(VideoFormat::MAX_TARGET.pixel_rate(), 3840 * 2160 * 165);
    }
}
