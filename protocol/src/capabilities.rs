//! The client's decoding capabilities, and the format actually streamed.
//!
//! The client announces what its hardware decoder can do, and the server
//! brings the requested format within those limits with [`negotiate`]: a less
//! powerful machine gets a stream it can decode rather than a refusal.

use serde::{Deserialize, Serialize};

use crate::video::{BitDepth, ChromaSampling, FormatLimit, Resolution, VideoFormat};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DecoderCapabilities {
    pub max_resolution: Resolution,
    pub max_fps: u16,
    /// Decodable pixels per second (width × height × frames per second).
    pub max_pixel_rate: u64,
    pub max_chroma: ChromaSampling,
    pub max_bit_depth: BitDepth,
    pub hdr: bool,
}

/// The format closest to `requested` that the client can decode.
pub fn negotiate(requested: &VideoFormat, caps: &DecoderCapabilities) -> VideoFormat {
    let chroma = requested.chroma.min(caps.max_chroma);
    let bit_depth = requested.bit_depth.min(caps.max_bit_depth);
    let resolution = fit_resolution(requested.resolution, caps.max_resolution, chroma);
    let fps = requested.fps.min(caps.max_fps);
    let fps = limit_fps(resolution, fps, caps.max_pixel_rate);
    VideoFormat {
        resolution,
        fps,
        chroma,
        bit_depth,
        hdr: requested.hdr && caps.hdr && bit_depth == BitDepth::Ten,
        ..*requested
    }
}

/// What [`negotiate`] lowered in `requested` because of the client's decoder.
pub fn decoder_limits(requested: &VideoFormat, negotiated: &VideoFormat) -> Vec<FormatLimit> {
    let lowered = [
        (negotiated.chroma < requested.chroma, FormatLimit::DecoderChroma),
        (negotiated.bit_depth < requested.bit_depth, FormatLimit::DecoderBitDepth),
        (requested.hdr && !negotiated.hdr, FormatLimit::DecoderHdr),
        (negotiated.resolution != requested.resolution, FormatLimit::DecoderResolution),
        (negotiated.fps < requested.fps, FormatLimit::DecoderFps),
    ];
    lowered.into_iter().filter_map(|(is_lowered, limit)| is_lowered.then_some(limit)).collect()
}

/// Scaled down keeping the aspect ratio, to even dimensions when chroma is subsampled.
fn fit_resolution(requested: Resolution, max: Resolution, chroma: ChromaSampling) -> Resolution {
    let fitted = if requested.fits_in(max) {
        requested
    } else {
        let scale_w = max.width as f64 / requested.width as f64;
        let scale_h = max.height as f64 / requested.height as f64;
        let scale = scale_w.min(scale_h);
        Resolution {
            width: (requested.width as f64 * scale).floor() as u32,
            height: (requested.height as f64 * scale).floor() as u32,
        }
    };
    match chroma {
        ChromaSampling::Yuv420 => Resolution { width: fitted.width & !1, height: fitted.height & !1 },
        ChromaSampling::Yuv444 => fitted,
    }
}

fn limit_fps(resolution: Resolution, fps: u16, max_pixel_rate: u64) -> u16 {
    let pixels = resolution.pixels().max(1);
    let allowed = max_pixel_rate / pixels;
    fps.min(u16::try_from(allowed).unwrap_or(u16::MAX)).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unlimited() -> DecoderCapabilities {
        DecoderCapabilities {
            max_resolution: Resolution { width: 8192, height: 4320 },
            max_fps: 240,
            max_pixel_rate: u64::MAX,
            max_chroma: ChromaSampling::Yuv444,
            max_bit_depth: BitDepth::Ten,
            hdr: true,
        }
    }

    #[test]
    fn keeps_a_format_within_capabilities() {
        let requested = VideoFormat::MAX_TARGET;
        assert_eq!(negotiate(&requested, &unlimited()), requested);
    }

    #[test]
    fn falls_back_to_420_8_bit_without_hdr() {
        let caps =
            DecoderCapabilities { max_chroma: ChromaSampling::Yuv420, max_bit_depth: BitDepth::Eight, ..unlimited() };
        let format = negotiate(&VideoFormat::MAX_TARGET, &caps);
        assert_eq!(format.chroma, ChromaSampling::Yuv420);
        assert_eq!(format.bit_depth, BitDepth::Eight);
        assert!(!format.hdr);
        assert_eq!(
            decoder_limits(&VideoFormat::MAX_TARGET, &format),
            [FormatLimit::DecoderChroma, FormatLimit::DecoderBitDepth, FormatLimit::DecoderHdr]
        );
    }

    #[test]
    fn no_limit_within_capabilities() {
        let requested = VideoFormat::MAX_TARGET;
        assert!(decoder_limits(&requested, &negotiate(&requested, &unlimited())).is_empty());
    }

    #[test]
    fn lowers_fps_to_the_pixel_rate() {
        let caps = DecoderCapabilities { max_pixel_rate: 3840 * 2160 * 120, ..unlimited() };
        let format = negotiate(&VideoFormat::MAX_TARGET, &caps);
        assert_eq!(format.resolution, Resolution::UHD);
        assert_eq!(format.fps, 120);
        assert_eq!(decoder_limits(&VideoFormat::MAX_TARGET, &format), [FormatLimit::DecoderFps]);
    }

    #[test]
    fn ultrawide_fits_where_4k_does_not() {
        let caps = DecoderCapabilities { max_pixel_rate: 3840 * 2160 * 120, ..unlimited() };
        let requested = VideoFormat { resolution: Resolution::DUAL_FHD, fps: 165, ..VideoFormat::MAX_TARGET };
        assert_eq!(negotiate(&requested, &caps).fps, 165);
    }

    #[test]
    fn scales_down_keeping_aspect_ratio() {
        let caps = DecoderCapabilities { max_resolution: Resolution { width: 4096, height: 2304 }, ..unlimited() };
        let requested = VideoFormat { resolution: Resolution { width: 7680, height: 2160 }, ..VideoFormat::MAX_TARGET };
        assert_eq!(negotiate(&requested, &caps).resolution, Resolution { width: 4096, height: 1152 });
    }

    #[test]
    fn rounds_to_even_dimensions_in_420() {
        let resolution = fit_resolution(
            Resolution { width: 1001, height: 1001 },
            Resolution { width: 4096, height: 4096 },
            ChromaSampling::Yuv420,
        );
        assert_eq!(resolution, Resolution { width: 1000, height: 1000 });
    }
}
