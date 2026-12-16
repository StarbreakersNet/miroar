//! Découpage d'une image encodée en datagrammes UDP.

use std::fmt;

use crate::packet::{HEADER_LEN, PacketHeader, PacketKind};

/// Taille d'un datagramme : sous la MTU Ethernet de 1500 octets (moins les 28 d'IP et d'UDP),
/// avec une marge pour le chiffrement à venir.
pub const MAX_DATAGRAM_LEN: usize = 1400;
pub const MAX_PAYLOAD_LEN: usize = MAX_DATAGRAM_LEN - HEADER_LEN;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameInfo {
    pub frame_index: u32,
    pub capture_time_us: u64,
    pub is_keyframe: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FragmentError {
    /// Plus de fragments que le champ de l'en-tête n'en compte.
    FrameTooLarge(usize),
    EmptyPayloadLen,
}

impl fmt::Display for FragmentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::FrameTooLarge(len) => write!(f, "image de {len} octets, trop grande pour un envoi"),
            Self::EmptyPayloadLen => write!(f, "taille de fragment nulle"),
        }
    }
}

impl std::error::Error for FragmentError {}

/// Les fragments d'une image, chacun avec son en-tête, sans copier les données.
/// Une image vide donne un seul fragment vide.
pub fn fragments<'a>(
    frame: FrameInfo,
    data: &'a [u8],
    max_payload_len: usize,
) -> Result<impl ExactSizeIterator<Item = (PacketHeader, &'a [u8])> + 'a, FragmentError> {
    if max_payload_len == 0 {
        return Err(FragmentError::EmptyPayloadLen);
    }
    let count = data.len().div_ceil(max_payload_len).max(1);
    let fragment_count = u16::try_from(count).map_err(|_| FragmentError::FrameTooLarge(data.len()))?;
    Ok((0..fragment_count).map(move |index| {
        let start = (usize::from(index) * max_payload_len).min(data.len());
        let end = (start + max_payload_len).min(data.len());
        let header = PacketHeader {
            kind: PacketKind::Video,
            is_keyframe: frame.is_keyframe,
            frame_index: frame.frame_index,
            fragment_index: index,
            fragment_count,
            capture_time_us: frame.capture_time_us,
        };
        (header, &data[start..end])
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: FrameInfo = FrameInfo { frame_index: 42, capture_time_us: 1_000, is_keyframe: false };

    #[test]
    fn splits_into_numbered_fragments() {
        let data: Vec<u8> = (0..=9).collect();
        let parts: Vec<_> = fragments(FRAME, &data, 4).unwrap().collect();
        assert_eq!(parts.len(), 3);
        assert_eq!(parts[0].1, &[0, 1, 2, 3]);
        assert_eq!(parts[2].1, &[8, 9]);
        assert!(parts.iter().all(|(header, _)| header.fragment_count == 3 && header.frame_index == 42));
        assert_eq!(parts.iter().map(|(header, _)| header.fragment_index).collect::<Vec<_>>(), [0, 1, 2]);
    }

    #[test]
    fn exact_multiple_has_no_empty_tail() {
        let data = [0u8; 8];
        assert_eq!(fragments(FRAME, &data, 4).unwrap().len(), 2);
    }

    #[test]
    fn empty_frame_is_one_empty_fragment() {
        let parts: Vec<_> = fragments(FRAME, &[], MAX_PAYLOAD_LEN).unwrap().collect();
        assert_eq!(parts.len(), 1);
        assert!(parts[0].1.is_empty());
    }

    #[test]
    fn refuses_too_many_fragments() {
        let data = vec![0u8; usize::from(u16::MAX) + 1];
        assert_eq!(fragments(FRAME, &data, 1).err(), Some(FragmentError::FrameTooLarge(data.len())));
    }
}
