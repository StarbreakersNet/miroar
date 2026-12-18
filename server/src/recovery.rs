//! Repairing the client's picture after a lost frame. A keyframe repairs anything but weighs
//! several times a normal frame; when the encoder can, it instead stops referencing the lost frames
//! (reference frame invalidation) and the next frame, of normal size, is a recovery frame.

use std::sync::{Mutex, MutexGuard};

/// What the next encoded frame must do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Recovery {
    #[default]
    None,
    Keyframe,
    /// The last `frames` frames sent never reached the client's decoder: reference none of them,
    /// or fall back to a keyframe.
    Invalidate {
        frames: u32,
    },
}

impl Recovery {
    pub fn is_needed(self) -> bool {
        self != Self::None
    }
}

/// The client's requests, turned into what the next frame must do.
#[derive(Debug, Default)]
pub struct RecoveryPlanner {
    next_index: u32,
    wants_keyframe: bool,
    /// First frame to stop referencing, waiting for the next frame.
    lost_from: Option<u32>,
    last_repair: Option<Repair>,
}

/// Frame `frame` repairs every frame lost from `from` on.
#[derive(Debug, Clone, Copy)]
struct Repair {
    from: u32,
    frame: u32,
}

impl RecoveryPlanner {
    pub fn request_keyframe(&mut self) {
        self.wants_keyframe = true;
    }

    /// The client lost frames from `first` on, and saw up to `last`.
    pub fn report_lost(&mut self, first: u32, last: u32) {
        let is_being_repaired = self.last_repair.is_some_and(|repair| first >= repair.from && last < repair.frame);
        if first < self.next_index && !is_being_repaired {
            self.lost_from = Some(self.lost_from.map_or(first, |earlier| earlier.min(first)));
        }
    }

    /// What the next frame must do, when the encoder can invalidate frames or not.
    pub fn next(&self, can_invalidate: bool) -> Recovery {
        match self.lost_from {
            _ if self.wants_keyframe => Recovery::Keyframe,
            Some(first) if can_invalidate => Recovery::Invalidate { frames: self.next_index - first },
            Some(_) => Recovery::Keyframe,
            None => Recovery::None,
        }
    }

    /// The index of the next frame sent.
    pub fn next_index(&self) -> u32 {
        self.next_index
    }

    /// A frame was sent with the index [`Self::next_index`] gave, encoded for `asked`.
    pub fn sent(&mut self, asked: Recovery, is_keyframe: bool, is_recovery: bool) {
        let frame = self.next_index;
        if is_keyframe {
            self.last_repair = Some(Repair { from: 0, frame });
            self.wants_keyframe = false;
            self.lost_from = None;
        } else if is_recovery && let Recovery::Invalidate { frames } = asked {
            let from = frame.wrapping_sub(frames);
            self.last_repair = Some(Repair { from, frame });
            // A loss reported during the encoding is repaired too if it came after `from`.
            if self.lost_from.is_some_and(|first| first >= from) {
                self.lost_from = None;
            }
        }
        self.next_index = self.next_index.wrapping_add(1);
    }
}

/// The planner shared by the control connection, which takes the requests, and the encoding thread.
pub fn lock(planner: &Mutex<RecoveryPlanner>) -> MutexGuard<'_, RecoveryPlanner> {
    planner.lock().unwrap_or_else(|e| e.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sends the next frame as an encoder that can invalidate frames would.
    fn send(planner: &mut RecoveryPlanner) -> Recovery {
        let asked = planner.next(true);
        planner.sent(asked, asked == Recovery::Keyframe, matches!(asked, Recovery::Invalidate { .. }));
        asked
    }

    fn planner_after(frames: u32) -> RecoveryPlanner {
        let mut planner = RecoveryPlanner::default();
        planner.request_keyframe();
        for _ in 0..frames {
            send(&mut planner);
        }
        planner
    }

    #[test]
    fn nothing_to_do_without_a_request() {
        let planner = planner_after(5);
        assert_eq!(planner.next_index(), 5);
        assert_eq!(planner.next(true), Recovery::None);
    }

    #[test]
    fn invalidates_from_the_first_lost_frame_to_the_last_sent() {
        let mut planner = planner_after(10);
        planner.report_lost(7, 8);
        assert_eq!(planner.next(true), Recovery::Invalidate { frames: 3 });
        assert_eq!(planner.next(false), Recovery::Keyframe);
        send(&mut planner);
        assert_eq!(planner.next(true), Recovery::None);
    }

    #[test]
    fn a_keyframe_request_wins() {
        let mut planner = planner_after(10);
        planner.report_lost(7, 8);
        planner.request_keyframe();
        assert_eq!(send(&mut planner), Recovery::Keyframe);
        assert_eq!(planner.next(true), Recovery::None);
    }

    #[test]
    fn a_frame_not_sent_yet_cannot_be_lost() {
        let mut planner = planner_after(10);
        planner.report_lost(10, 10);
        assert_eq!(planner.next(true), Recovery::None);
    }

    #[test]
    fn reports_waiting_for_the_recovery_frame_are_already_answered() {
        let mut planner = planner_after(10);
        planner.report_lost(7, 8);
        send(&mut planner);
        // Frame 9, sent before the recovery frame 10, was lost too.
        planner.report_lost(7, 9);
        assert_eq!(planner.next(true), Recovery::None);
    }

    #[test]
    fn a_lost_recovery_frame_is_repaired_again() {
        let mut planner = planner_after(10);
        planner.report_lost(7, 8);
        send(&mut planner);
        send(&mut planner);
        planner.report_lost(7, 11);
        assert_eq!(planner.next(true), Recovery::Invalidate { frames: 5 });
    }

    #[test]
    fn a_keyframe_answers_every_earlier_loss() {
        let mut planner = planner_after(10);
        planner.report_lost(4, 6);
        planner.request_keyframe();
        send(&mut planner);
        planner.report_lost(4, 9);
        assert_eq!(planner.next(true), Recovery::None);
        planner.report_lost(11, 12);
        assert_eq!(planner.next(true), Recovery::None, "frame 11 is not sent yet");
        send(&mut planner);
        send(&mut planner);
        planner.report_lost(11, 12);
        assert_eq!(planner.next(true), Recovery::Invalidate { frames: 2 });
    }

    #[test]
    fn two_losses_before_the_repair_invalidate_from_the_first() {
        let mut planner = planner_after(10);
        planner.report_lost(8, 9);
        planner.report_lost(6, 9);
        assert_eq!(planner.next(true), Recovery::Invalidate { frames: 4 });
    }

    #[test]
    fn a_loss_reported_while_encoding_the_recovery_frame() {
        let mut planner = planner_after(10);
        planner.report_lost(7, 8);
        let asked = planner.next(true);
        planner.report_lost(8, 9);
        planner.sent(asked, false, true);
        assert_eq!(planner.next(true), Recovery::None, "frame 8 was invalidated too");

        planner.report_lost(9, 9);
        assert_eq!(planner.next(true), Recovery::None, "frame 10 repairs from 7 on");
    }

    #[test]
    fn an_encoder_falling_back_to_a_keyframe_repairs_too() {
        let mut planner = planner_after(10);
        planner.report_lost(7, 8);
        let asked = planner.next(true);
        planner.sent(asked, true, false);
        planner.report_lost(7, 9);
        assert_eq!(planner.next(true), Recovery::None);
    }
}
