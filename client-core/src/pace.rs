//! The pace of the connection's progress on screen: each step shows long enough to be seen, even when
//! the connection is already further, then everything done shows for a while before the stream.

use std::time::{Duration, Instant};

use crate::platform::ConnectStep;

pub const STEP_TIME: Duration = Duration::from_millis(400);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stage {
    /// Running, the steps before it being done.
    Step(ConnectStep),
    /// Every step is done.
    Ready,
    /// The progress leaves for the stream.
    Over,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Advance {
    Show(Stage),
    /// Nothing changes before then.
    Wait(Duration),
    /// The connection has not gone further.
    Idle,
}

#[derive(Debug, Clone, Copy)]
pub struct Pace {
    shown: Stage,
    since: Instant,
    reached: Stage,
    ready_pause: Duration,
}

impl Pace {
    /// The first step shows from `now`.
    pub fn new(now: Instant, ready_pause: Duration) -> Self {
        let first = Stage::Step(ConnectStep::Host);
        Self { shown: first, since: now, reached: first, ready_pause }
    }

    /// The connection is at `step`.
    pub fn reach(&mut self, step: ConnectStep) {
        self.reached = self.reached.max(Stage::Step(step));
    }

    /// The stream plays.
    pub fn finish(&mut self) {
        self.reached = Stage::Over;
    }

    /// The step the connection is at, which the screen may not show yet.
    pub fn current_step(&self) -> ConnectStep {
        match self.reached {
            Stage::Step(step) => step,
            Stage::Ready | Stage::Over => ConnectStep::Audio,
        }
    }

    /// Goes one stage further if it is time: to call again until it has nothing to show.
    pub fn advance(&mut self, now: Instant) -> Advance {
        if self.shown >= self.reached {
            return Advance::Idle;
        }
        let (time, next) = match self.shown {
            Stage::Step(step) => (STEP_TIME, after(step)),
            Stage::Ready | Stage::Over => (self.ready_pause, Stage::Over),
        };
        let left = time.saturating_sub(now.saturating_duration_since(self.since));
        if left > Duration::ZERO {
            return Advance::Wait(left);
        }
        (self.shown, self.since) = (next, now);
        Advance::Show(next)
    }
}

fn after(step: ConnectStep) -> Stage {
    ConnectStep::ALL.into_iter().find(|&next| next > step).map_or(Stage::Ready, Stage::Step)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAUSE: Duration = Duration::from_secs(1);

    /// What shows, and when, once nothing more is to come.
    fn play(pace: &mut Pace, start: Instant, mut now: Instant) -> Vec<(u128, Stage)> {
        let mut shown = Vec::new();
        loop {
            match pace.advance(now) {
                Advance::Show(stage) => shown.push(((now - start).as_millis(), stage)),
                Advance::Wait(left) => now += left,
                Advance::Idle => return shown,
            }
        }
    }

    #[test]
    fn an_instant_connection_still_shows_every_step_then_the_pause() {
        let start = Instant::now();
        let mut pace = Pace::new(start, PAUSE);
        pace.finish();
        let expected = [
            (400, Stage::Step(ConnectStep::Pairing)),
            (800, Stage::Step(ConnectStep::Video)),
            (1200, Stage::Step(ConnectStep::Audio)),
            (1600, Stage::Ready),
            (2600, Stage::Over),
        ];
        assert_eq!(play(&mut pace, start, start), expected);
    }

    #[test]
    fn a_step_that_lasts_does_not_wait_more() {
        let start = Instant::now();
        let mut pace = Pace::new(start, PAUSE);
        assert_eq!(play(&mut pace, start, start), []);
        let later = start + Duration::from_secs(3);
        pace.reach(ConnectStep::Pairing);
        assert_eq!(play(&mut pace, start, later), [(3000, Stage::Step(ConnectStep::Pairing))]);
    }

    #[test]
    fn the_pause_starts_once_the_last_step_is_done() {
        let start = Instant::now();
        let mut pace = Pace::new(start, PAUSE);
        pace.reach(ConnectStep::Audio);
        assert_eq!(play(&mut pace, start, start).len(), 3);
        pace.finish();
        let later = start + Duration::from_secs(5);
        assert_eq!(play(&mut pace, start, later), [(5000, Stage::Ready), (6000, Stage::Over)]);
    }

    #[test]
    fn without_a_pause_the_stream_follows_the_last_step() {
        let start = Instant::now();
        let mut pace = Pace::new(start, Duration::ZERO);
        pace.finish();
        assert_eq!(play(&mut pace, start, start).last(), Some(&(1600, Stage::Over)));
    }

    #[test]
    fn a_failure_is_told_at_the_step_the_connection_reached() {
        let mut pace = Pace::new(Instant::now(), PAUSE);
        pace.reach(ConnectStep::Video);
        pace.reach(ConnectStep::Host);
        assert_eq!(pace.current_step(), ConnectStep::Video);
        pace.finish();
        assert_eq!(pace.current_step(), ConnectStep::Audio);
    }
}
