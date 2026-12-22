//! UDP datagrams: plaintext header (big-endian), encrypted payload, authentication tag.
//!
//! | Bytes | Field |
//! |---|---|
//! | 0..2 | `b"MR"` |
//! | 2 | protocol version |
//! | 3 | type: 1 video, 2 audio |
//! | 4 | flags (bit 0: keyframe, bit 1: recovery frame, bit 2: starts with a layout) |
//! | 5 | reserved, 0 |
//! | 6..10 | frame number (or audio packet number) |
//! | 10..14 | frame size, in bytes |
//! | 14..16 | shard number: data first, then parity (FEC) |
//! | 16..18 | number of data shards |
//! | 18..20 | number of parity shards |
//! | 20..28 | capture time on the server, in microseconds (server clock) |
//!
//! Then the shard, encrypted with AES-256-GCM using the header as associated data,
//! then the 16-byte tag (see `crypto`).

use std::fmt;

use crate::PROTOCOL_VERSION;

pub const MAGIC: [u8; 2] = *b"MR";
pub const HEADER_LEN: usize = 28;

const FLAG_KEYFRAME: u8 = 1;
const FLAG_RECOVERY: u8 = 2;
const FLAG_LAYOUT: u8 = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum PacketKind {
    Video = 1,
    Audio = 2,
}

impl TryFrom<u8> for PacketKind {
    type Error = PacketError;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            1 => Ok(Self::Video),
            2 => Ok(Self::Audio),
            other => Err(PacketError::UnknownKind(other)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PacketHeader {
    pub kind: PacketKind,
    pub is_keyframe: bool,
    /// References none of the frames the client reported lost: it decodes again from here.
    pub is_recovery: bool,
    /// The frame starts with a [`Layout`](crate::layout::Layout), before the picture; only for a client
    /// that asked to hide the desktop.
    pub has_layout: bool,
    pub frame_index: u32,
    pub frame_len: u32,
    pub shard_index: u16,
    pub data_shards: u16,
    pub parity_shards: u16,
    pub capture_time_us: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PacketError {
    TooShort(usize),
    BadMagic,
    UnsupportedVersion(u8),
    UnknownKind(u8),
    InvalidShard { index: u16, data: u16, parity: u16 },
}

impl fmt::Display for PacketError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooShort(len) => write!(f, "packet too short ({len} bytes)"),
            Self::BadMagic => write!(f, "not a Miroar packet"),
            Self::UnsupportedVersion(version) => {
                write!(f, "protocol version {version}, expected {PROTOCOL_VERSION}")
            }
            Self::UnknownKind(kind) => write!(f, "unknown packet type ({kind})"),
            Self::InvalidShard { index, data, parity } => {
                write!(f, "shard {index} out of {data} data and {parity} parity")
            }
        }
    }
}

impl std::error::Error for PacketError {}

impl PacketHeader {
    pub fn total_shards(&self) -> u16 {
        self.data_shards + self.parity_shards
    }

    pub fn write_to(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&MAGIC);
        out.push(PROTOCOL_VERSION);
        out.push(self.kind as u8);
        let mut flags = 0;
        if self.is_keyframe {
            flags |= FLAG_KEYFRAME;
        }
        if self.is_recovery {
            flags |= FLAG_RECOVERY;
        }
        if self.has_layout {
            flags |= FLAG_LAYOUT;
        }
        out.push(flags);
        out.push(0);
        out.extend_from_slice(&self.frame_index.to_be_bytes());
        out.extend_from_slice(&self.frame_len.to_be_bytes());
        out.extend_from_slice(&self.shard_index.to_be_bytes());
        out.extend_from_slice(&self.data_shards.to_be_bytes());
        out.extend_from_slice(&self.parity_shards.to_be_bytes());
        out.extend_from_slice(&self.capture_time_us.to_be_bytes());
    }

    pub fn parse(header: &[u8; HEADER_LEN]) -> Result<Self, PacketError> {
        if header[0..2] != MAGIC {
            return Err(PacketError::BadMagic);
        }
        if header[2] != PROTOCOL_VERSION {
            return Err(PacketError::UnsupportedVersion(header[2]));
        }
        let parsed = Self {
            kind: PacketKind::try_from(header[3])?,
            is_keyframe: header[4] & FLAG_KEYFRAME != 0,
            is_recovery: header[4] & FLAG_RECOVERY != 0,
            has_layout: header[4] & FLAG_LAYOUT != 0,
            frame_index: u32::from_be_bytes(array(&header[6..10])),
            frame_len: u32::from_be_bytes(array(&header[10..14])),
            shard_index: u16::from_be_bytes(array(&header[14..16])),
            data_shards: u16::from_be_bytes(array(&header[16..18])),
            parity_shards: u16::from_be_bytes(array(&header[18..20])),
            capture_time_us: u64::from_be_bytes(array(&header[20..28])),
        };
        let total = u32::from(parsed.data_shards) + u32::from(parsed.parity_shards);
        if parsed.data_shards == 0 || u32::from(parsed.shard_index) >= total || total > u32::from(u16::MAX) {
            return Err(PacketError::InvalidShard {
                index: parsed.shard_index,
                data: parsed.data_shards,
                parity: parsed.parity_shards,
            });
        }
        Ok(parsed)
    }
}

fn array<const N: usize>(bytes: &[u8]) -> [u8; N] {
    bytes.try_into().expect("slice of the right length")
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn sample() -> PacketHeader {
        PacketHeader {
            kind: PacketKind::Video,
            is_keyframe: true,
            is_recovery: false,
            has_layout: false,
            frame_index: 0x0102_0304,
            frame_len: 5000,
            shard_index: 2,
            data_shards: 4,
            parity_shards: 1,
            capture_time_us: 0x0A0B_0C0D_0E0F_1011,
        }
    }

    fn bytes(header: &PacketHeader) -> [u8; HEADER_LEN] {
        let mut out = Vec::new();
        header.write_to(&mut out);
        out.try_into().unwrap()
    }

    #[test]
    fn round_trips() {
        assert_eq!(PacketHeader::parse(&bytes(&sample())), Ok(sample()));
    }

    #[test]
    fn writes_big_endian() {
        assert_eq!(&bytes(&sample())[..10], &[b'M', b'R', PROTOCOL_VERSION, 1, 1, 0, 1, 2, 3, 4]);
    }

    #[test]
    fn recovery_flag_is_bit_one() {
        let recovery = PacketHeader { is_keyframe: false, is_recovery: true, ..sample() };
        assert_eq!(bytes(&recovery)[4], 2);
        assert_eq!(PacketHeader::parse(&bytes(&recovery)), Ok(recovery));
    }

    #[test]
    fn layout_flag_is_bit_two() {
        let with_layout = PacketHeader { has_layout: true, ..sample() };
        assert_eq!(bytes(&with_layout)[4], 5);
        assert_eq!(PacketHeader::parse(&bytes(&with_layout)), Ok(with_layout));
    }

    #[test]
    fn rejects_foreign_and_newer_packets() {
        let mut foreign = bytes(&sample());
        foreign[0] = b'X';
        assert_eq!(PacketHeader::parse(&foreign), Err(PacketError::BadMagic));

        let mut newer = bytes(&sample());
        newer[2] = PROTOCOL_VERSION + 1;
        assert_eq!(PacketHeader::parse(&newer), Err(PacketError::UnsupportedVersion(PROTOCOL_VERSION + 1)));
    }

    #[test]
    fn rejects_shard_out_of_range() {
        let header = PacketHeader { shard_index: 5, ..sample() };
        assert_eq!(
            PacketHeader::parse(&bytes(&header)),
            Err(PacketError::InvalidShard { index: 5, data: 4, parity: 1 })
        );
        let header = PacketHeader { data_shards: 0, shard_index: 0, ..sample() };
        assert!(PacketHeader::parse(&bytes(&header)).is_err());
    }
}
