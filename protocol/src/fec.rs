//! Splitting a frame into shards, and forward error correction (FEC, Reed-Solomon).
//!
//! A frame becomes `n` data shards of the same size (the last one padded
//! with zeros) and `p` parity shards: any `n` shards out of the `n + p`
//! are enough to rebuild it, without waiting for a resend. The client gives up
//! on a frame older than a complete frame:
//! low latency comes before completeness.

use std::collections::BTreeMap;
use std::fmt;

use reed_solomon_simd::{ReedSolomonDecoder, ReedSolomonEncoder};

use crate::crypto::TAG_LEN;
use crate::packet::{HEADER_LEN, PacketHeader, PacketKind};

/// Datagram size: below the 1500-byte Ethernet MTU, minus 28 bytes of IP and UDP.
pub const MAX_DATAGRAM_LEN: usize = 1400;
/// Even: required by the Reed-Solomon library.
pub const MAX_SHARD_LEN: usize = (MAX_DATAGRAM_LEN - HEADER_LEN - TAG_LEN) & !1;
/// Maximum number of incomplete frames kept waiting, on the client.
const MAX_PENDING: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameInfo {
    pub kind: PacketKind,
    pub frame_index: u32,
    pub capture_time_us: u64,
    pub is_keyframe: bool,
    pub is_recovery: bool,
    pub has_layout: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FecError {
    FrameTooLarge(usize),
    Codec,
}

impl fmt::Display for FecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::FrameTooLarge(len) => write!(f, "frame of {len} bytes, too large to send"),
            Self::Codec => write!(f, "Reed-Solomon coding failed"),
        }
    }
}

impl std::error::Error for FecError {}

/// Number of data shards and common shard size for a frame of `frame_len` bytes.
pub fn shard_layout(frame_len: usize) -> (usize, usize) {
    let data_shards = frame_len.div_ceil(MAX_SHARD_LEN).max(1);
    let shard_len = frame_len.div_ceil(data_shards).max(2).next_multiple_of(2);
    (data_shards, shard_len)
}

/// At least two parity shards as soon as FEC is on: with only one, a small frame
/// is lost at the second missing packet, and asking for it again costs a keyframe.
const MIN_PARITY_SHARDS: usize = 2;

/// Parity shards to repair `percent`% of losses, at least `MIN_PARITY_SHARDS` as soon as `percent` > 0.
pub fn parity_count(data_shards: usize, percent: u8) -> usize {
    if percent == 0 { 0 } else { (data_shards * usize::from(percent)).div_ceil(100).max(MIN_PARITY_SHARDS) }
}

#[derive(Default)]
pub struct FecEncoder {
    buffer: Vec<u8>,
    encoder: Option<ReedSolomonEncoder>,
}

pub struct EncodedFrame<'a> {
    template: PacketHeader,
    shard_len: usize,
    buffer: &'a [u8],
}

impl EncodedFrame<'_> {
    pub fn len(&self) -> usize {
        usize::from(self.template.total_shards())
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn shards(&self) -> impl Iterator<Item = (PacketHeader, &[u8])> {
        self.buffer.chunks_exact(self.shard_len).enumerate().map(|(index, shard)| {
            let header = PacketHeader { shard_index: index as u16, ..self.template };
            (header, shard)
        })
    }
}

impl FecEncoder {
    /// Splits `data` and computes the parity. Buffers are reused from one frame to the next.
    pub fn encode(&mut self, frame: FrameInfo, data: &[u8], parity_percent: u8) -> Result<EncodedFrame<'_>, FecError> {
        let (data_shards, shard_len) = shard_layout(data.len());
        let parity_shards = parity_count(data_shards, parity_percent);
        let too_large = FecError::FrameTooLarge(data.len());
        let frame_len = u32::try_from(data.len()).map_err(|_| too_large)?;
        let total = u16::try_from(data_shards + parity_shards).map_err(|_| too_large)?;
        if parity_shards > 0 && !ReedSolomonEncoder::supports(data_shards, parity_shards) {
            return Err(too_large);
        }

        self.buffer.clear();
        self.buffer.extend_from_slice(data);
        self.buffer.resize(data_shards * shard_len, 0);
        if parity_shards > 0 {
            self.append_parity(data_shards, parity_shards, shard_len)?;
        }
        let template = PacketHeader {
            kind: frame.kind,
            is_keyframe: frame.is_keyframe,
            is_recovery: frame.is_recovery,
            has_layout: frame.has_layout,
            frame_index: frame.frame_index,
            frame_len,
            shard_index: 0,
            data_shards: data_shards as u16,
            parity_shards: total - data_shards as u16,
            capture_time_us: frame.capture_time_us,
        };
        Ok(EncodedFrame { template, shard_len, buffer: &self.buffer })
    }

    fn append_parity(&mut self, data_shards: usize, parity_shards: usize, shard_len: usize) -> Result<(), FecError> {
        let encoder = match &mut self.encoder {
            Some(encoder) => {
                encoder.reset(data_shards, parity_shards, shard_len).map_err(|_| FecError::Codec)?;
                encoder
            }
            slot => slot
                .insert(ReedSolomonEncoder::new(data_shards, parity_shards, shard_len).map_err(|_| FecError::Codec)?),
        };
        for shard in self.buffer.chunks_exact(shard_len) {
            encoder.add_original_shard(shard).map_err(|_| FecError::Codec)?;
        }
        let result = encoder.encode().map_err(|_| FecError::Codec)?;
        for parity in result.recovery_iter() {
            self.buffer.extend_from_slice(parity);
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompleteFrame {
    pub kind: PacketKind,
    pub frame_index: u32,
    pub capture_time_us: u64,
    pub is_keyframe: bool,
    /// References none of the frames the client reported lost.
    pub is_recovery: bool,
    /// `data` starts with a [`Layout`](crate::layout::Layout), before the picture.
    pub has_layout: bool,
    pub data: Vec<u8>,
    /// Rebuilt thanks to the parity.
    pub was_recovered: bool,
}

struct PartialFrame {
    first: PacketHeader,
    shard_len: usize,
    shards: Vec<u8>,
    present: Vec<bool>,
    data_received: usize,
    total_received: usize,
}

impl PartialFrame {
    fn new(header: &PacketHeader, shard_len: usize) -> Self {
        let total = usize::from(header.total_shards());
        Self {
            first: *header,
            shard_len,
            shards: vec![0; total * shard_len],
            present: vec![false; total],
            data_received: 0,
            total_received: 0,
        }
    }

    fn matches(&self, header: &PacketHeader, payload: &[u8]) -> bool {
        header.frame_len == self.first.frame_len
            && header.data_shards == self.first.data_shards
            && header.parity_shards == self.first.parity_shards
            && payload.len() == self.shard_len
    }

    fn data_shards(&self) -> usize {
        usize::from(self.first.data_shards)
    }

    fn insert(&mut self, index: usize, payload: &[u8]) {
        if !self.present[index] {
            self.shards[index * self.shard_len..(index + 1) * self.shard_len].copy_from_slice(payload);
            self.present[index] = true;
            self.total_received += 1;
            if index < self.data_shards() {
                self.data_received += 1;
            }
        }
    }

    fn can_complete(&self) -> bool {
        self.total_received >= self.data_shards()
    }

    fn into_complete(mut self, was_recovered: bool) -> CompleteFrame {
        self.shards.truncate(self.first.frame_len as usize);
        CompleteFrame {
            kind: self.first.kind,
            frame_index: self.first.frame_index,
            capture_time_us: self.first.capture_time_us,
            is_keyframe: self.first.is_keyframe,
            is_recovery: self.first.is_recovery,
            has_layout: self.first.has_layout,
            data: self.shards,
            was_recovered,
        }
    }
}

/// Reassembles frames from shards, repairing losses with the parity.
#[derive(Default)]
pub struct FrameAssembler {
    pending: BTreeMap<u32, PartialFrame>,
    /// Newest frame completed or given up: shards of older frames are ignored.
    last_done: Option<u32>,
    /// First frame lost since [`Self::take_first_lost`].
    first_lost: Option<u32>,
    decoder: Option<ReedSolomonDecoder>,
    frames_lost: u64,
    frames_recovered: u64,
    shards_recovered: u64,
}

impl FrameAssembler {
    pub fn frames_lost(&self) -> u64 {
        self.frames_lost
    }

    pub fn frames_recovered(&self) -> u64 {
        self.frames_recovered
    }

    /// Data shards rebuilt by the parity: datagrams lost (or arrived too late) on the way.
    pub fn shards_recovered(&self) -> u64 {
        self.shards_recovered
    }

    /// The first frame lost since the last call: a newer frame completed first, or it waited too long.
    pub fn take_first_lost(&mut self) -> Option<u32> {
        self.first_lost.take()
    }

    /// The newest frame of which a shard arrived.
    pub fn newest_frame(&self) -> Option<u32> {
        self.pending.last_key_value().map(|(index, _)| *index).or(self.last_done)
    }

    pub fn reset(&mut self) {
        self.pending.clear();
        self.last_done = None;
        self.first_lost = None;
    }

    /// Adds a decrypted shard; returns the frame if it completes it.
    pub fn push(&mut self, header: &PacketHeader, payload: &[u8]) -> Option<CompleteFrame> {
        if self.last_done.is_some_and(|last| header.frame_index <= last) {
            return None;
        }
        let frame = self.pending.entry(header.frame_index).or_insert_with(|| PartialFrame::new(header, payload.len()));
        if !frame.matches(header, payload) {
            return None;
        }
        frame.insert(usize::from(header.shard_index), payload);
        if frame.can_complete() {
            return self.complete(header.frame_index);
        }
        self.drop_excess_pending();
        None
    }

    fn complete(&mut self, frame_index: u32) -> Option<CompleteFrame> {
        let mut newer = self.pending.split_off(&frame_index);
        let mut frame = newer.remove(&frame_index).expect("pending frame");
        let missing = frame.data_shards() - frame.data_received;
        let was_recovered = missing > 0;
        if was_recovered && !self.recover(&mut frame) {
            self.pending.insert(frame_index, frame);
            self.pending.append(&mut newer);
            return None;
        }
        if let Some(previous) = frame_index.checked_sub(1) {
            self.give_up_until(previous);
        }
        self.pending = newer;
        self.last_done = Some(frame_index);
        self.frames_recovered += u64::from(was_recovered);
        self.shards_recovered += missing as u64;
        Some(frame.into_complete(was_recovered))
    }

    fn recover(&mut self, frame: &mut PartialFrame) -> bool {
        let (data, parity, len) = (frame.data_shards(), usize::from(frame.first.parity_shards), frame.shard_len);
        let decoder = match &mut self.decoder {
            Some(decoder) => decoder.reset(data, parity, len).map(|()| decoder),
            slot => ReedSolomonDecoder::new(data, parity, len).map(|decoder| slot.insert(decoder)),
        };
        let Ok(decoder) = decoder else {
            return false;
        };
        for (index, shard) in frame.shards.chunks_exact(len).enumerate().filter(|(index, _)| frame.present[*index]) {
            let added = if index < data {
                decoder.add_original_shard(index, shard)
            } else {
                decoder.add_recovery_shard(index - data, shard)
            };
            if added.is_err() {
                return false;
            }
        }
        let Ok(result) = decoder.decode() else {
            return false;
        };
        for (index, shard) in result.restored_original_iter() {
            frame.shards[index * len..(index + 1) * len].copy_from_slice(shard);
        }
        true
    }

    fn drop_excess_pending(&mut self) {
        while self.pending.len() > MAX_PENDING
            && let Some(&oldest) = self.pending.keys().next()
        {
            self.give_up_until(oldest);
            self.pending.remove(&oldest);
            self.last_done = Some(oldest);
        }
    }

    /// Counts as lost every frame after the last one done up to `index`, received in part or not at all.
    fn give_up_until(&mut self, index: u32) {
        let (first, count) = match self.last_done {
            Some(last) if index > last => (last + 1, u64::from(index - last)),
            Some(_) => return,
            None => match self.pending.first_key_value() {
                Some((&first, _)) if first <= index => (first, self.pending.range(..=index).count() as u64),
                _ => return,
            },
        };
        self.frames_lost += count;
        self.first_lost.get_or_insert(first);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(frame_index: u32) -> FrameInfo {
        FrameInfo {
            kind: PacketKind::Video,
            frame_index,
            capture_time_us: 10,
            is_keyframe: frame_index == 0,
            is_recovery: false,
            has_layout: false,
        }
    }

    fn sample_data(len: usize) -> Vec<u8> {
        (0..len).map(|index| (index * 7 % 251) as u8).collect()
    }

    fn encode(index: u32, data: &[u8], percent: u8) -> Vec<(PacketHeader, Vec<u8>)> {
        let mut encoder = FecEncoder::default();
        let encoded = encoder.encode(frame(index), data, percent).unwrap();
        encoded.shards().map(|(header, shard)| (header, shard.to_vec())).collect()
    }

    #[test]
    fn layout_uses_even_equal_shards() {
        assert_eq!(shard_layout(0), (1, 2));
        assert_eq!(shard_layout(5), (1, 6));
        assert_eq!(shard_layout(MAX_SHARD_LEN), (1, MAX_SHARD_LEN));
        assert_eq!(shard_layout(MAX_SHARD_LEN + 1), (2, MAX_SHARD_LEN / 2 + 2));
        assert_eq!(MAX_SHARD_LEN % 2, 0);
    }

    #[test]
    fn parity_rounds_up() {
        assert_eq!(parity_count(10, 0), 0);
        assert_eq!(parity_count(1, 10), 2);
        assert_eq!(parity_count(10, 10), 2);
        assert_eq!(parity_count(31, 10), 4);
    }

    #[test]
    fn rebuilds_without_loss_in_any_order() {
        let data = sample_data(10_000);
        let mut parts = encode(0, &data, 20);
        parts.reverse();
        let mut assembler = FrameAssembler::default();
        let complete: Vec<_> = parts.iter().filter_map(|(header, shard)| assembler.push(header, shard)).collect();
        assert_eq!(complete.len(), 1);
        assert_eq!(complete[0].data, data);
        assert!(complete[0].is_keyframe);
    }

    #[test]
    fn repairs_lost_data_shards_with_parity() {
        let data = sample_data(20_000);
        let parts = encode(1, &data, 20);
        let data_shards = usize::from(parts[0].0.data_shards);
        let parity = usize::from(parts[0].0.parity_shards);
        assert_eq!(parity, 3);
        let mut assembler = FrameAssembler::default();
        let mut complete = None;
        for (header, shard) in parts.iter().skip(parity) {
            complete = complete.or(assembler.push(header, shard));
        }
        let complete = complete.expect("repaired frame");
        assert_eq!(complete.data, data);
        assert!(complete.was_recovered);
        assert_eq!(assembler.frames_recovered(), 1);
        assert_eq!(assembler.shards_recovered(), parity as u64);
        assert!(data_shards > parity);
    }

    #[test]
    fn too_many_losses_lose_the_frame() {
        let parts = encode(1, &sample_data(20_000), 10);
        let mut assembler = FrameAssembler::default();
        for (header, shard) in parts.iter().skip(3) {
            assert_eq!(assembler.push(header, shard), None);
        }
        for (header, shard) in encode(2, b"suivante", 10) {
            assembler.push(&header, &shard);
        }
        assert_eq!(assembler.frames_lost(), 1);
    }

    #[test]
    fn ignores_duplicates_and_late_shards() {
        let parts = encode(3, &sample_data(2000), 0);
        assert_eq!(parts.len(), 2);
        let mut assembler = FrameAssembler::default();
        assert_eq!(assembler.push(&parts[0].0, &parts[0].1), None);
        assert_eq!(assembler.push(&parts[0].0, &parts[0].1), None);
        assert!(assembler.push(&parts[1].0, &parts[1].1).is_some());
        assert_eq!(assembler.push(&parts[1].0, &parts[1].1), None);
    }

    #[test]
    fn bounds_pending_frames() {
        let mut assembler = FrameAssembler::default();
        for index in 0..(MAX_PENDING as u32 + 3) {
            let parts = encode(index, &sample_data(3000), 0);
            assembler.push(&parts[0].0, &parts[0].1);
        }
        assert_eq!(assembler.frames_lost(), 3);
        assert_eq!(assembler.take_first_lost(), Some(0));
        assert_eq!(assembler.newest_frame(), Some(MAX_PENDING as u32 + 2));
    }

    #[test]
    fn counts_frames_missing_entirely_and_tells_the_first_lost() {
        let mut assembler = FrameAssembler::default();
        for index in [0, 1, 4] {
            for (header, shard) in encode(index, b"frame", 0) {
                assembler.push(&header, &shard);
            }
        }
        assert_eq!(assembler.frames_lost(), 2);
        assert_eq!(assembler.take_first_lost(), Some(2));
        assert_eq!(assembler.take_first_lost(), None);
        assert_eq!(assembler.newest_frame(), Some(4));
    }

    #[test]
    fn carries_the_flags() {
        let info = FrameInfo { is_recovery: true, has_layout: true, ..frame(5) };
        let mut encoder = FecEncoder::default();
        let encoded = encoder.encode(info, b"recovery", 0).unwrap();
        let mut assembler = FrameAssembler::default();
        let complete = encoded.shards().find_map(|(header, shard)| assembler.push(&header, shard)).unwrap();
        assert!(complete.is_recovery && complete.has_layout);
    }

    #[test]
    fn encoder_reuses_buffers_across_sizes() {
        let mut encoder = FecEncoder::default();
        let big = sample_data(50_000);
        assert!(encoder.encode(frame(0), &big, 10).unwrap().len() > 30);
        let small = encoder.encode(frame(1), b"abc", 10).unwrap();
        assert_eq!(small.len(), 3);
        assert!(small.shards().all(|(_, shard)| shard.len() == 4));
    }
}
