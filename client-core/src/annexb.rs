//! HEVC stream in Annex B format (NVENC): splitting into NAL units, parameter sets,
//! and conversion to the length-prefixed format VideoToolbox expects.
//!
//! No system dependency: tested on Linux, used by the macOS decoder.

/// Size of the length prefix written by [`to_length_prefixed`].
pub const LENGTH_PREFIX: usize = 4;

const VPS: u8 = 32;
const SPS: u8 = 33;
const PPS: u8 = 34;
const ACCESS_UNIT_DELIMITER: u8 = 35;

/// NAL units of an Annex B stream, without their start codes (`00 00 01` or `00 00 00 01`).
pub fn nal_units(data: &[u8]) -> impl Iterator<Item = &[u8]> {
    let mut rest = skip_start_code(data);
    std::iter::from_fn(move || {
        let current = rest?;
        let (unit, next) = match find_start_code(current) {
            Some((start, after)) => (&current[..start], Some(&current[after..])),
            None => (current, None),
        };
        rest = next;
        Some(trim_trailing_zeros(unit))
    })
    .filter(|unit| !unit.is_empty())
}

/// Type of an HEVC NAL unit (6 bits after the forbidden bit).
pub fn nal_type(unit: &[u8]) -> Option<u8> {
    unit.first().map(|header| (header >> 1) & 0x3f)
}

/// VPS, SPS and PPS of a keyframe, in this order, as expected by
/// `CMVideoFormatDescriptionCreateFromHEVCParameterSets`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ParameterSets {
    pub vps: Vec<u8>,
    pub sps: Vec<u8>,
    pub pps: Vec<u8>,
}

impl ParameterSets {
    /// A frame's parameter sets, if all three are there.
    pub fn find(data: &[u8]) -> Option<Self> {
        let mut sets = Self::default();
        for unit in nal_units(data) {
            match nal_type(unit) {
                Some(VPS) => unit.clone_into(&mut sets.vps),
                Some(SPS) => unit.clone_into(&mut sets.sps),
                Some(PPS) => unit.clone_into(&mut sets.pps),
                _ => {}
            }
        }
        let is_complete = !sets.vps.is_empty() && !sets.sps.is_empty() && !sets.pps.is_empty();
        is_complete.then_some(sets)
    }

    pub fn as_slices(&self) -> [&[u8]; 3] {
        [&self.vps, &self.sps, &self.pps]
    }
}

/// Writes the frame's units into `out`, each preceded by its 4-byte length (big-endian).
/// Parameter sets and delimiters are left out: the format description already carries them.
pub fn to_length_prefixed(data: &[u8], out: &mut Vec<u8>) {
    out.clear();
    for unit in nal_units(data) {
        if matches!(nal_type(unit), Some(VPS | SPS | PPS | ACCESS_UNIT_DELIMITER)) {
            continue;
        }
        let len = u32::try_from(unit.len()).expect("a NAL unit fits in 32 bits");
        out.extend_from_slice(&len.to_be_bytes());
        out.extend_from_slice(unit);
    }
}

fn skip_start_code(data: &[u8]) -> Option<&[u8]> {
    match find_start_code(data) {
        Some((_, after)) => Some(&data[after..]),
        None if data.is_empty() => None,
        None => Some(data),
    }
}

/// Position of the next `00 00 01` code, and position right after it.
fn find_start_code(data: &[u8]) -> Option<(usize, usize)> {
    data.windows(3).position(|window| window == [0, 0, 1]).map(|start| (start, start + 3))
}

/// The leading zero of a 4-byte start code stays attached to the previous unit.
fn trim_trailing_zeros(unit: &[u8]) -> &[u8] {
    let end = unit.iter().rposition(|&byte| byte != 0).map_or(0, |last| last + 1);
    &unit[..end]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header(kind: u8) -> u8 {
        kind << 1
    }

    fn keyframe() -> Vec<u8> {
        let mut data = vec![0, 0, 0, 1, header(ACCESS_UNIT_DELIMITER), 1, 0x50];
        data.extend([0, 0, 0, 1, header(VPS), 1, 0xaa]);
        data.extend([0, 0, 0, 1, header(SPS), 1, 0xbb, 0xbc]);
        data.extend([0, 0, 1, header(PPS), 1, 0xcc]);
        data.extend([0, 0, 1, header(19), 1, 0xdd, 0x00, 0x00, 0x03, 0xde]);
        data
    }

    #[test]
    fn splits_on_three_and_four_byte_start_codes() {
        let units: Vec<_> = nal_units(&keyframe()).map(nal_type).collect();
        assert_eq!(units, [Some(ACCESS_UNIT_DELIMITER), Some(VPS), Some(SPS), Some(PPS), Some(19)]);
    }

    #[test]
    fn keeps_emulation_prevention_bytes() {
        let last = nal_units(&keyframe()).last().unwrap().to_vec();
        assert_eq!(last, [header(19), 1, 0xdd, 0x00, 0x00, 0x03, 0xde]);
    }

    #[test]
    fn finds_parameter_sets() {
        let sets = ParameterSets::find(&keyframe()).unwrap();
        assert_eq!(sets.vps, [header(VPS), 1, 0xaa]);
        assert_eq!(sets.sps, [header(SPS), 1, 0xbb, 0xbc]);
        assert_eq!(sets.pps, [header(PPS), 1, 0xcc]);
    }

    #[test]
    fn no_parameter_sets_in_a_delta_frame() {
        assert_eq!(ParameterSets::find(&[0, 0, 0, 1, header(1), 1, 0x42]), None);
    }

    #[test]
    fn converts_to_length_prefixed_slices_only() {
        let mut out = vec![0xff];
        to_length_prefixed(&keyframe(), &mut out);
        assert_eq!(out, [0, 0, 0, 7, header(19), 1, 0xdd, 0x00, 0x00, 0x03, 0xde]);
    }

    #[test]
    fn accepts_data_without_a_leading_start_code() {
        let data = [header(1), 1, 0x42];
        let units: Vec<_> = nal_units(&data).collect();
        assert_eq!(units, [data]);
        assert_eq!(nal_units(&[]).count(), 0);
    }
}
