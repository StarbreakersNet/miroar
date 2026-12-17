//! Video format of a stream: what the server encodes and the client decodes.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Codec {
    Hevc,
}

/// Chroma subsampling. Ordered: `Yuv444` is the most faithful.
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
    /// 32:9 ultrawide, two Full HD displays side by side.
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
    /// Frames per second.
    pub fps: u16,
    pub codec: Codec,
    pub chroma: ChromaSampling,
    pub bit_depth: BitDepth,
    /// HDR10 (PQ, BT.2020): requires 10-bit.
    pub hdr: bool,
    pub bitrate_kbps: u32,
}

/// A display of the host, listed for the client to choose the captured one.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HostDisplay {
    /// Stays the same across restarts and display rearrangements.
    pub id: String,
    /// The monitor's name; empty when the system does not give it.
    pub name: String,
    pub resolution: Resolution,
    pub refresh_hz: Option<u16>,
    pub is_primary: bool,
    pub is_hdr: bool,
    /// The host can capture and encode it (its GPU is supported).
    pub can_stream: bool,
}

/// Color state of the captured display on the host, announced when the stream starts and shown in
/// the client's statistics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceColor {
    /// Windows shows the display in HDR.
    pub is_hdr_display: bool,
    /// The desktop is captured as Windows composes it in HDR, without its 8-bit conversion.
    pub is_hdr_capture: bool,
    /// White level of SDR apps (Windows "SDR content brightness" setting).
    pub sdr_white_nits: u16,
}

impl VideoFormat {
    /// Highest target planned by Miroar: 4K at 165 fps, 10-bit HEVC 4:4:4.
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
