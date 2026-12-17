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
    /// Requested by the client: the host display's own resolution, reduced only to fit the decoder.
    pub const NATIVE: Self = Self { width: 0, height: 0 };

    pub const fn is_native(self) -> bool {
        self.width == 0 || self.height == 0
    }

    /// Reduced to fit in `limit`, keeping its proportions; never enlarged. A reduced size is even,
    /// as 4:2:0 and encoders require.
    pub fn fit_within(self, limit: Self) -> Self {
        if limit.is_native() || self.fits_in(limit) {
            return self;
        }
        let scale =
            (f64::from(limit.width) / f64::from(self.width)).min(f64::from(limit.height) / f64::from(self.height));
        let even = |value: u32| ((f64::from(value) * scale) as u32 & !1).max(2);
        Self { width: even(self.width), height: even(self.height) }
    }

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

/// Hardware encoder of the host's GPU.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EncoderKind {
    /// NVIDIA.
    Nvenc,
    /// AMD.
    Amf,
    /// Intel Quick Sync Video.
    Qsv,
    /// No encoder: synthetic frames.
    TestPattern,
}

impl EncoderKind {
    /// Written without access to the hardware: may fail where NVENC works.
    pub const fn is_experimental(self) -> bool {
        matches!(self, Self::Amf | Self::Qsv)
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Nvenc => "NVENC",
            Self::Amf => "AMF",
            Self::Qsv => "Quick Sync",
            Self::TestPattern => "test pattern",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EncoderInfo {
    pub kind: EncoderKind,
    /// Name of the GPU, as Windows reports it.
    pub gpu: String,
}

/// Why the streamed format is below the one asked for: each one is logged, shown by
/// `--check` and announced to the client, which explains it to the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FormatLimit {
    DecoderChroma,
    DecoderBitDepth,
    DecoderHdr,
    DecoderResolution,
    DecoderFps,
    EncoderChroma,
    EncoderBitDepth,
    /// HDR is not enabled in Windows for the captured display.
    HostDisplaySdr,
    /// The HDR desktop could not be captured as Windows composes it.
    HdrCaptureUnavailable,
}

impl FormatLimit {
    /// For the logs: what was lowered, and why.
    pub const fn describe(self) -> &'static str {
        match self {
            Self::DecoderChroma => "4:2:0 instead of 4:4:4: the client's decoder cannot decode HEVC 4:4:4",
            Self::DecoderBitDepth => "8-bit instead of 10-bit: the client's decoder cannot decode 10-bit HEVC",
            Self::DecoderHdr => "SDR instead of HDR: the client cannot show HDR",
            Self::DecoderResolution => "resolution lowered to what the client's decoder accepts",
            Self::DecoderFps => "frame rate lowered to what the client's decoder sustains",
            Self::EncoderChroma => "4:2:0 instead of 4:4:4: the host's GPU cannot encode HEVC 4:4:4",
            Self::EncoderBitDepth => "8-bit instead of 10-bit: the host's GPU cannot encode 10-bit HEVC",
            Self::HostDisplaySdr => "SDR instead of HDR: HDR is not enabled in Windows for this display",
            Self::HdrCaptureUnavailable => "SDR instead of HDR: the HDR desktop could not be captured",
        }
    }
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
            resolution: Resolution::NATIVE,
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
    fn a_resolution_is_reduced_keeping_its_proportions() {
        let uhd = Resolution::UHD;
        assert_eq!(uhd.fit_within(Resolution::NATIVE), uhd);
        assert_eq!(uhd.fit_within(Resolution { width: 7680, height: 4320 }), uhd);
        assert_eq!(uhd.fit_within(Resolution { width: 1920, height: 1080 }), Resolution { width: 1920, height: 1080 });
        assert_eq!(
            Resolution::DUAL_FHD.fit_within(Resolution { width: 1920, height: 1080 }),
            Resolution { width: 1920, height: 540 }
        );
        assert_eq!(
            Resolution { width: 3440, height: 1440 }.fit_within(Resolution { width: 2560, height: 1440 }),
            Resolution { width: 2560, height: 1070 }
        );
    }

    #[test]
    fn serializes_for_the_front() {
        let json = serde_json::to_value(VideoFormat::default()).unwrap();
        assert_eq!(
            json,
            serde_json::json!({
                "resolution": { "width": 0, "height": 0 },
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
    fn limits_and_encoders_travel_in_camel_case() {
        assert_eq!(serde_json::to_value(FormatLimit::EncoderChroma).unwrap(), "encoderChroma");
        assert_eq!(serde_json::to_value(EncoderKind::TestPattern).unwrap(), "testPattern");
        assert!(EncoderKind::Amf.is_experimental() && !EncoderKind::Nvenc.is_experimental());
    }

    #[test]
    fn pixel_rate_of_max_target() {
        assert_eq!(VideoFormat::MAX_TARGET.pixel_rate(), 3840 * 2160 * 165);
    }
}
