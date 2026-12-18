//! What the decoder may take after a lost frame. The frames that follow it reference it, so none
//! is decoded until a keyframe, or until the recovery frame the host encodes without referencing
//! the lost frames when it can (see `ClientMessage::FramesLost`).

use std::time::{Duration, Instant};

/// Without the recovery frame after this long, a keyframe is asked for.
const RECOVERY_TIMEOUT: Duration = Duration::from_millis(100);

/// What to ask the host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Request {
    Keyframe,
    FramesLost { first: u32, last: u32 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Decoding,
    WaitingKeyframe,
    /// Frames from `first` on were not decoded.
    WaitingRecovery {
        first: u32,
        since: Instant,
    },
}

#[derive(Debug)]
pub struct FrameRecovery {
    can_invalidate: bool,
    state: State,
}

impl FrameRecovery {
    /// Nothing is decodable before the first keyframe.
    pub fn new(can_invalidate: bool) -> Self {
        Self { can_invalidate, state: State::WaitingKeyframe }
    }

    /// Frames from `first` on are lost; `newest` is the newest frame seen.
    pub fn lost(&mut self, first: u32, newest: u32, now: Instant) -> Request {
        match self.state {
            State::Decoding if self.can_invalidate => {
                self.state = State::WaitingRecovery { first, since: now };
                Request::FramesLost { first, last: newest }
            }
            State::WaitingRecovery { first, .. } => Request::FramesLost { first, last: newest },
            State::Decoding | State::WaitingKeyframe => {
                self.state = State::WaitingKeyframe;
                Request::Keyframe
            }
        }
    }

    /// Whether a complete frame goes to the decoder.
    pub fn accepts(&mut self, frame_index: u32, is_keyframe: bool, is_recovery: bool) -> bool {
        let accepts = match self.state {
            _ if is_keyframe => true,
            State::Decoding => true,
            State::WaitingRecovery { first, .. } => is_recovery && frame_index > first,
            State::WaitingKeyframe => false,
        };
        if accepts {
            self.state = State::Decoding;
        }
        accepts
    }

    /// The decoder lost track: only a keyframe helps.
    pub fn decoder_failed(&mut self) {
        self.state = State::WaitingKeyframe;
    }

    /// After a refused frame: whether to ask for a keyframe, still waited for or overdue.
    pub fn needs_keyframe(&mut self, now: Instant) -> bool {
        match self.state {
            State::WaitingRecovery { since, .. } if now.duration_since(since) >= RECOVERY_TIMEOUT => {
                self.state = State::WaitingKeyframe;
                true
            }
            State::WaitingKeyframe => true,
            State::Decoding | State::WaitingRecovery { .. } => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decoding(can_invalidate: bool) -> FrameRecovery {
        let mut recovery = FrameRecovery::new(can_invalidate);
        assert!(recovery.accepts(0, true, false));
        recovery
    }

    #[test]
    fn waits_for_the_first_keyframe() {
        let mut recovery = FrameRecovery::new(true);
        assert!(!recovery.accepts(0, false, false));
        assert!(!recovery.accepts(1, false, true));
        assert!(recovery.needs_keyframe(Instant::now()));
        assert!(recovery.accepts(2, true, false));
        assert!(recovery.accepts(3, false, false));
    }

    #[test]
    fn a_loss_waits_for_the_recovery_frame() {
        let mut recovery = decoding(true);
        let now = Instant::now();
        assert_eq!(recovery.lost(5, 6, now), Request::FramesLost { first: 5, last: 6 });
        assert!(!recovery.accepts(6, false, false));
        assert!(!recovery.needs_keyframe(now));
        assert_eq!(recovery.lost(7, 8, now), Request::FramesLost { first: 5, last: 8 }, "still from frame 5");
        assert!(recovery.accepts(9, false, true));
        assert!(recovery.accepts(10, false, false));
    }

    #[test]
    fn a_keyframe_also_ends_the_wait() {
        let mut recovery = decoding(true);
        recovery.lost(5, 5, Instant::now());
        assert!(recovery.accepts(8, true, false));
        assert!(recovery.accepts(9, false, false));
    }

    #[test]
    fn without_invalidation_a_loss_asks_for_a_keyframe() {
        let mut recovery = decoding(false);
        assert_eq!(recovery.lost(5, 6, Instant::now()), Request::Keyframe);
        assert!(!recovery.accepts(7, false, true));
        assert!(recovery.accepts(8, true, false));
    }

    #[test]
    fn asks_for_a_keyframe_when_the_recovery_frame_is_late() {
        let mut recovery = decoding(true);
        let lost_at = Instant::now();
        recovery.lost(5, 5, lost_at);
        assert!(recovery.needs_keyframe(lost_at + RECOVERY_TIMEOUT));
        assert!(!recovery.accepts(9, false, true), "a keyframe is awaited now");
        assert_eq!(recovery.lost(10, 10, lost_at), Request::Keyframe);
    }

    #[test]
    fn a_decoder_failure_waits_for_a_keyframe() {
        let mut recovery = decoding(true);
        recovery.decoder_failed();
        assert!(!recovery.accepts(3, false, true));
        assert!(recovery.accepts(4, true, false));
    }
}
