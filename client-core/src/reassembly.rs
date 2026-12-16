//! Réassemblage des images à partir des fragments UDP.
//!
//! Faible latence d'abord : dès qu'une image est complète, les images plus
//! anciennes encore incomplètes sont abandonnées et comptées perdues. Un
//! fragment d'une image déjà dépassée est ignoré.

use std::collections::BTreeMap;

use miroar_protocol::packet::PacketHeader;

/// Images incomplètes gardées en attente au plus.
const MAX_PENDING: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompleteFrame {
    pub frame_index: u32,
    pub capture_time_us: u64,
    pub is_keyframe: bool,
    pub data: Vec<u8>,
}

struct PartialFrame {
    capture_time_us: u64,
    is_keyframe: bool,
    fragments: Vec<Option<Vec<u8>>>,
    received: usize,
}

impl PartialFrame {
    fn new(header: &PacketHeader) -> Self {
        Self {
            capture_time_us: header.capture_time_us,
            is_keyframe: header.is_keyframe,
            fragments: vec![None; usize::from(header.fragment_count)],
            received: 0,
        }
    }

    fn is_complete(&self) -> bool {
        self.received == self.fragments.len()
    }

    fn into_complete(self, frame_index: u32) -> CompleteFrame {
        CompleteFrame {
            frame_index,
            capture_time_us: self.capture_time_us,
            is_keyframe: self.is_keyframe,
            data: self.fragments.into_iter().flatten().flatten().collect(),
        }
    }
}

#[derive(Default)]
pub struct Reassembler {
    pending: BTreeMap<u32, PartialFrame>,
    last_completed: Option<u32>,
    frames_lost: u64,
}

impl Reassembler {
    pub fn frames_lost(&self) -> u64 {
        self.frames_lost
    }

    /// Ajoute un fragment, et rend l'image s'il la complète.
    pub fn push(&mut self, header: &PacketHeader, payload: &[u8]) -> Option<CompleteFrame> {
        if self.last_completed.is_some_and(|last| header.frame_index <= last) {
            return None;
        }
        let frame = self.pending.entry(header.frame_index).or_insert_with(|| PartialFrame::new(header));
        if frame.fragments.len() != usize::from(header.fragment_count) {
            return None;
        }
        let slot = frame.fragments.get_mut(usize::from(header.fragment_index))?;
        if slot.is_some() {
            return None;
        }
        *slot = Some(payload.to_vec());
        frame.received += 1;
        if frame.is_complete() {
            return Some(self.complete(header.frame_index));
        }
        self.drop_excess_pending();
        None
    }

    fn complete(&mut self, frame_index: u32) -> CompleteFrame {
        let newer = self.pending.split_off(&frame_index);
        self.frames_lost += self.pending.len() as u64;
        self.pending = newer;
        let frame = self.pending.remove(&frame_index).expect("image complète en attente");
        self.last_completed = Some(frame_index);
        frame.into_complete(frame_index)
    }

    fn drop_excess_pending(&mut self) {
        while self.pending.len() > MAX_PENDING {
            self.pending.pop_first();
            self.frames_lost += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use miroar_protocol::fragment::{FrameInfo, fragments};

    use super::*;

    fn packets(frame_index: u32, data: &[u8]) -> Vec<(PacketHeader, Vec<u8>)> {
        let frame = FrameInfo { frame_index, capture_time_us: 10, is_keyframe: frame_index == 0 };
        fragments(frame, data, 3).unwrap().map(|(header, payload)| (header, payload.to_vec())).collect()
    }

    #[test]
    fn rebuilds_a_frame_received_out_of_order() {
        let mut reassembler = Reassembler::default();
        let mut parts = packets(0, b"abcdefgh");
        parts.reverse();
        let (last, rest) = parts.split_last().unwrap();
        for (header, payload) in rest {
            assert_eq!(reassembler.push(header, payload), None);
        }
        let frame = reassembler.push(&last.0, &last.1).unwrap();
        assert_eq!(frame.data, b"abcdefgh");
        assert!(frame.is_keyframe);
    }

    #[test]
    fn ignores_duplicates_and_late_fragments() {
        let mut reassembler = Reassembler::default();
        let parts = packets(1, b"abcd");
        assert_eq!(reassembler.push(&parts[0].0, &parts[0].1), None);
        assert_eq!(reassembler.push(&parts[0].0, &parts[0].1), None);
        assert!(reassembler.push(&parts[1].0, &parts[1].1).is_some());
        assert_eq!(reassembler.push(&parts[1].0, &parts[1].1), None);
    }

    #[test]
    fn counts_older_incomplete_frames_as_lost() {
        let mut reassembler = Reassembler::default();
        let incomplete = packets(1, b"abcdef");
        reassembler.push(&incomplete[0].0, &incomplete[0].1);
        for (header, payload) in packets(2, b"xy") {
            assert!(reassembler.push(&header, &payload).is_some());
        }
        assert_eq!(reassembler.frames_lost(), 1);
        assert_eq!(reassembler.push(&incomplete[1].0, &incomplete[1].1), None);
    }

    #[test]
    fn bounds_pending_frames() {
        let mut reassembler = Reassembler::default();
        for index in 0..(MAX_PENDING as u32 + 3) {
            let parts = packets(index, b"abcdef");
            reassembler.push(&parts[0].0, &parts[0].1);
        }
        assert_eq!(reassembler.frames_lost(), 3);
    }
}
