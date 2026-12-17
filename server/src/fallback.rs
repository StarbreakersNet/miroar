//! The formats a GPU encoder tries, best first, when it refuses the one asked for.

use std::cmp::Reverse;

use miroar_protocol::video::{BitDepth, ChromaSampling, FormatLimit};

pub type Sampling = (ChromaSampling, BitDepth);

const ALL: [Sampling; 4] = [
    (ChromaSampling::Yuv444, BitDepth::Ten),
    (ChromaSampling::Yuv444, BitDepth::Eight),
    (ChromaSampling::Yuv420, BitDepth::Ten),
    (ChromaSampling::Yuv420, BitDepth::Eight),
];

/// From `requested` down to 4:2:0 8-bit. With HDR possible, 10-bit (which HDR needs) goes before
/// 4:4:4; otherwise 4:4:4 (sharp text) goes before 10-bit (smooth gradients).
pub fn ladder(requested: Sampling, is_hdr_possible: bool) -> Vec<Sampling> {
    let mut samplings: Vec<Sampling> =
        ALL.into_iter().filter(|&(chroma, bit_depth)| chroma <= requested.0 && bit_depth <= requested.1).collect();
    if is_hdr_possible {
        samplings.sort_by_key(|&(chroma, bit_depth)| Reverse((bit_depth, chroma)));
    } else {
        samplings.sort_by_key(|&sampling| Reverse(sampling));
    }
    samplings
}

/// What the encoder lowered between `requested` and `chosen`.
pub fn encoder_limits(requested: Sampling, chosen: Sampling) -> Vec<FormatLimit> {
    let lowered =
        [(chosen.0 < requested.0, FormatLimit::EncoderChroma), (chosen.1 < requested.1, FormatLimit::EncoderBitDepth)];
    lowered.into_iter().filter_map(|(is_lowered, limit)| is_lowered.then_some(limit)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const BEST: Sampling = (ChromaSampling::Yuv444, BitDepth::Ten);

    #[test]
    fn sdr_keeps_444_before_10_bit() {
        assert_eq!(
            ladder(BEST, false),
            [
                BEST,
                (ChromaSampling::Yuv444, BitDepth::Eight),
                (ChromaSampling::Yuv420, BitDepth::Ten),
                (ChromaSampling::Yuv420, BitDepth::Eight),
            ]
        );
    }

    #[test]
    fn hdr_keeps_10_bit_before_444() {
        assert_eq!(ladder(BEST, true)[1], (ChromaSampling::Yuv420, BitDepth::Ten));
    }

    #[test]
    fn never_goes_above_the_request() {
        assert_eq!(
            ladder((ChromaSampling::Yuv420, BitDepth::Eight), true),
            [(ChromaSampling::Yuv420, BitDepth::Eight)]
        );
    }

    #[test]
    fn names_what_was_lowered() {
        assert_eq!(encoder_limits(BEST, (ChromaSampling::Yuv420, BitDepth::Ten)), [FormatLimit::EncoderChroma]);
        assert_eq!(
            encoder_limits(BEST, (ChromaSampling::Yuv420, BitDepth::Eight)),
            [FormatLimit::EncoderChroma, FormatLimit::EncoderBitDepth]
        );
        assert!(encoder_limits(BEST, BEST).is_empty());
    }
}
