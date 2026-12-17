//! Flux HEVC au format Annex B (NVENC) : découpage en unités NAL, jeux de paramètres,
//! et conversion vers le format à longueurs préfixées qu'attend VideoToolbox.
//!
//! Aucune dépendance au système : testé sous Linux, utilisé par le décodeur macOS.

/// Taille du préfixe de longueur écrit par [`to_length_prefixed`].
pub const LENGTH_PREFIX: usize = 4;

const VPS: u8 = 32;
const SPS: u8 = 33;
const PPS: u8 = 34;
const ACCESS_UNIT_DELIMITER: u8 = 35;

/// Unités NAL d'un flux Annex B, sans leurs codes de début (`00 00 01` ou `00 00 00 01`).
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

/// Type d'une unité NAL HEVC (6 bits après le bit interdit).
pub fn nal_type(unit: &[u8]) -> Option<u8> {
    unit.first().map(|header| (header >> 1) & 0x3f)
}

/// VPS, SPS et PPS d'une image clé, dans cet ordre, tels que les attend
/// `CMVideoFormatDescriptionCreateFromHEVCParameterSets`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ParameterSets {
    pub vps: Vec<u8>,
    pub sps: Vec<u8>,
    pub pps: Vec<u8>,
}

impl ParameterSets {
    /// Les jeux de paramètres d'une image, s'ils y sont tous les trois.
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

/// Écrit dans `out` les unités de l'image précédées de leur longueur sur 4 octets (gros-boutiste).
/// Les jeux de paramètres et les délimiteurs sont omis : la description du format les porte déjà.
pub fn to_length_prefixed(data: &[u8], out: &mut Vec<u8>) {
    out.clear();
    for unit in nal_units(data) {
        if matches!(nal_type(unit), Some(VPS | SPS | PPS | ACCESS_UNIT_DELIMITER)) {
            continue;
        }
        let len = u32::try_from(unit.len()).expect("une unité NAL tient sur 32 bits");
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

/// Position du prochain code `00 00 01`, et position juste après lui.
fn find_start_code(data: &[u8]) -> Option<(usize, usize)> {
    data.windows(3).position(|window| window == [0, 0, 1]).map(|start| (start, start + 3))
}

/// Le zéro de tête d'un code de début sur 4 octets reste collé à l'unité précédente.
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
