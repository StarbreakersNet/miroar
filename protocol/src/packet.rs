//! En-tête des paquets UDP, en gros-boutiste.
//!
//! | Octets | Champ |
//! |---|---|
//! | 0..2 | `b"MR"` |
//! | 2 | version du protocole |
//! | 3 | type de paquet |
//! | 4 | drapeaux (bit 0 : image clé) |
//! | 5 | réservé, à 0 |
//! | 6..10 | numéro de l'image |
//! | 10..12 | numéro du fragment dans l'image |
//! | 12..14 | nombre de fragments de l'image |
//! | 14..22 | instant de la capture sur le serveur, en microsecondes |

use std::fmt;

use crate::PROTOCOL_VERSION;

pub const MAGIC: [u8; 2] = *b"MR";
pub const HEADER_LEN: usize = 22;

const FLAG_KEYFRAME: u8 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum PacketKind {
    Video = 1,
}

impl TryFrom<u8> for PacketKind {
    type Error = PacketError;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            1 => Ok(Self::Video),
            other => Err(PacketError::UnknownKind(other)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PacketHeader {
    pub kind: PacketKind,
    pub is_keyframe: bool,
    pub frame_index: u32,
    pub fragment_index: u16,
    pub fragment_count: u16,
    pub capture_time_us: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PacketError {
    TooShort(usize),
    BadMagic,
    UnsupportedVersion(u8),
    UnknownKind(u8),
    InvalidFragment { index: u16, count: u16 },
}

impl fmt::Display for PacketError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooShort(len) => write!(f, "paquet trop court ({len} octets, {HEADER_LEN} au moins)"),
            Self::BadMagic => write!(f, "paquet étranger à Miroar"),
            Self::UnsupportedVersion(version) => {
                write!(f, "version du protocole {version}, {PROTOCOL_VERSION} attendue")
            }
            Self::UnknownKind(kind) => write!(f, "type de paquet inconnu ({kind})"),
            Self::InvalidFragment { index, count } => write!(f, "fragment {index} sur {count}"),
        }
    }
}

impl std::error::Error for PacketError {}

impl PacketHeader {
    pub fn write_to(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&MAGIC);
        out.push(PROTOCOL_VERSION);
        out.push(self.kind as u8);
        out.push(if self.is_keyframe { FLAG_KEYFRAME } else { 0 });
        out.push(0);
        out.extend_from_slice(&self.frame_index.to_be_bytes());
        out.extend_from_slice(&self.fragment_index.to_be_bytes());
        out.extend_from_slice(&self.fragment_count.to_be_bytes());
        out.extend_from_slice(&self.capture_time_us.to_be_bytes());
    }

    /// Lit l'en-tête d'un datagramme et renvoie le reste, la charge utile.
    pub fn parse(datagram: &[u8]) -> Result<(Self, &[u8]), PacketError> {
        let Some((header, payload)) = datagram.split_first_chunk::<HEADER_LEN>() else {
            return Err(PacketError::TooShort(datagram.len()));
        };
        if header[0..2] != MAGIC {
            return Err(PacketError::BadMagic);
        }
        if header[2] != PROTOCOL_VERSION {
            return Err(PacketError::UnsupportedVersion(header[2]));
        }
        let kind = PacketKind::try_from(header[3])?;
        let fragment_index = u16::from_be_bytes([header[10], header[11]]);
        let fragment_count = u16::from_be_bytes([header[12], header[13]]);
        if fragment_index >= fragment_count {
            return Err(PacketError::InvalidFragment { index: fragment_index, count: fragment_count });
        }
        let parsed = Self {
            kind,
            is_keyframe: header[4] & FLAG_KEYFRAME != 0,
            frame_index: u32::from_be_bytes([header[6], header[7], header[8], header[9]]),
            fragment_index,
            fragment_count,
            capture_time_us: u64::from_be_bytes(header[14..22].try_into().expect("8 octets")),
        };
        Ok((parsed, payload))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> PacketHeader {
        PacketHeader {
            kind: PacketKind::Video,
            is_keyframe: true,
            frame_index: 0x0102_0304,
            fragment_index: 2,
            fragment_count: 7,
            capture_time_us: 0x0A0B_0C0D_0E0F_1011,
        }
    }

    #[test]
    fn round_trips_with_payload() {
        let mut datagram = Vec::new();
        sample().write_to(&mut datagram);
        assert_eq!(datagram.len(), HEADER_LEN);
        datagram.extend_from_slice(b"hevc");
        assert_eq!(PacketHeader::parse(&datagram), Ok((sample(), &b"hevc"[..])));
    }

    #[test]
    fn writes_big_endian() {
        let mut datagram = Vec::new();
        sample().write_to(&mut datagram);
        assert_eq!(&datagram[..10], &[b'M', b'R', PROTOCOL_VERSION, 1, 1, 0, 1, 2, 3, 4]);
    }

    #[test]
    fn rejects_short_foreign_and_newer_packets() {
        let mut datagram = Vec::new();
        sample().write_to(&mut datagram);
        assert_eq!(PacketHeader::parse(&datagram[..5]), Err(PacketError::TooShort(5)));

        let mut foreign = datagram.clone();
        foreign[0] = b'X';
        assert_eq!(PacketHeader::parse(&foreign), Err(PacketError::BadMagic));

        let mut newer = datagram.clone();
        newer[2] = PROTOCOL_VERSION + 1;
        assert_eq!(PacketHeader::parse(&newer), Err(PacketError::UnsupportedVersion(PROTOCOL_VERSION + 1)));
    }

    #[test]
    fn rejects_fragment_out_of_range() {
        let mut datagram = Vec::new();
        PacketHeader { fragment_index: 7, ..sample() }.write_to(&mut datagram);
        assert_eq!(PacketHeader::parse(&datagram), Err(PacketError::InvalidFragment { index: 7, count: 7 }));
    }
}
