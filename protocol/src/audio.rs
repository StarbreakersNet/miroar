//! Audio format: 16-bit PCM, 48 kHz, stereo, in 5 ms packets.
//!
//! No compression on the local network: 1.5 Mbit/s, sent twice (each
//! packet travels again with the next one), negligible next to the video,
//! without a codec's latency or loss. Opus will come for remote access.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioFormat {
    pub sample_rate: u32,
    pub channels: u16,
}

impl AudioFormat {
    pub const STEREO_48K: Self = Self { sample_rate: 48_000, channels: 2 };

    /// Samples (all channels together) in a 5 ms packet.
    pub const fn samples_per_packet(&self) -> usize {
        (self.sample_rate / 200) as usize * self.channels as usize
    }
}

/// `i16` samples to little-endian bytes, into `out` (cleared first).
pub fn encode_pcm(samples: &[i16], out: &mut Vec<u8>) {
    out.clear();
    out.extend(samples.iter().flat_map(|sample| sample.to_le_bytes()));
}

pub fn decode_pcm(bytes: &[u8]) -> impl Iterator<Item = i16> + '_ {
    bytes.as_chunks::<2>().0.iter().map(|pair| i16::from_le_bytes(*pair))
}

/// Float sample (-1 to 1) to `i16`, saturated.
pub fn f32_to_i16(sample: f32) -> i16 {
    (sample.clamp(-1.0, 1.0) * f32::from(i16::MAX)) as i16
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packet_is_5_ms() {
        assert_eq!(AudioFormat::STEREO_48K.samples_per_packet(), 480);
    }

    #[test]
    fn pcm_round_trip() {
        let mut bytes = Vec::new();
        encode_pcm(&[0, -1, i16::MAX, i16::MIN], &mut bytes);
        assert_eq!(bytes.len(), 8);
        assert_eq!(decode_pcm(&bytes).collect::<Vec<_>>(), [0, -1, i16::MAX, i16::MIN]);
    }

    #[test]
    fn float_conversion_saturates() {
        assert_eq!(f32_to_i16(2.0), i16::MAX);
        assert_eq!(f32_to_i16(-2.0), -i16::MAX);
        assert_eq!(f32_to_i16(0.0), 0);
    }
}
