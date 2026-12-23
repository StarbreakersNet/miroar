//! When frames reached the client's screen: what that adds to the latency, and how evenly it goes.
//!
//! A frame can only change on a fixed-rate screen at a refresh. Times that do not fall a whole number of
//! refreshes apart are therefore not those of the screen, whatever the system says: such a latency is
//! marked as uncertain instead of passing for a gain.

use std::sync::{Mutex, PoisonError};

use crate::platform::PresentTiming;

/// Two frames further apart than this say nothing about the pace: the host's picture stood still.
const LONGEST_INTERVAL_US: u64 = 100_000;
/// Share of a refresh within which an interval counts as a whole number of them.
const REFRESH_TOLERANCE: f64 = 0.1;
/// Times drawn at random would fall on a refresh one time in five.
const LEAST_ON_REFRESH: f64 = 0.5;
const LEAST_INTERVALS: u32 = 10;
/// Shorter runs are not worth a line in the logs.
const LEAST_REPORTED: u32 = 30;

/// A frame the display is done with, on the client clock (`now_us`).
#[derive(Debug, Clone, Copy)]
pub struct ScreenFrame {
    pub host_shown_us: Option<u64>,
    pub decoded_us: u64,
    /// `None` if a newer frame took its place before the screen showed it.
    pub on_screen_us: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ScreenCounts {
    pub shown: u32,
    pub never_shown: u32,
    /// From decoded to on screen.
    pub display_ms: Option<f64>,
    /// From shown on the host to on screen.
    pub total_latency_ms: Option<f64>,
    /// How far the time between two frames is from what it was on the host.
    pub unevenness_ms: Option<f64>,
    /// Share of the intervals that are a whole number of refreshes.
    pub on_refresh: Option<f64>,
}

impl ScreenCounts {
    fn is_off_refresh(&self) -> bool {
        self.on_refresh.is_some_and(|share| share < LEAST_ON_REFRESH)
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct Sums {
    shown: u32,
    never_shown: u32,
    display_us: u64,
    totals: u32,
    total_us: i64,
    intervals: u32,
    on_refresh: u32,
    paired: u32,
    uneven_us: u64,
}

impl Sums {
    fn counts(&self) -> ScreenCounts {
        ScreenCounts {
            shown: self.shown,
            never_shown: self.never_shown,
            display_ms: average_ms(self.display_us as f64, self.shown),
            total_latency_ms: average_ms(self.total_us as f64, self.totals),
            unevenness_ms: average_ms(self.uneven_us as f64, self.paired),
            on_refresh: (self.intervals >= LEAST_INTERVALS)
                .then(|| f64::from(self.on_refresh) / f64::from(self.intervals)),
        }
    }

    fn add(&mut self, frame: &ScreenFrame, previous: Option<Shown>, refresh_us: Option<f64>) {
        let Some(on_screen_us) = frame.on_screen_us else {
            self.never_shown += 1;
            return;
        };
        self.shown += 1;
        self.display_us += on_screen_us.saturating_sub(frame.decoded_us);
        if let Some(host_us) = frame.host_shown_us {
            self.total_us += on_screen_us as i64 - host_us as i64;
            self.totals += 1;
        }
        let Some(previous) = previous else {
            return;
        };
        let interval_us = on_screen_us.saturating_sub(previous.on_screen_us);
        if !(1..=LONGEST_INTERVAL_US).contains(&interval_us) {
            return;
        }
        if let Some(refresh_us) = refresh_us {
            let refreshes = interval_us as f64 / refresh_us;
            self.intervals += 1;
            self.on_refresh += u32::from((refreshes - refreshes.round()).abs() <= REFRESH_TOLERANCE);
        }
        if let (Some(host_us), Some(previous_host_us)) = (frame.host_shown_us, previous.host_shown_us) {
            self.uneven_us += interval_us.abs_diff(host_us.saturating_sub(previous_host_us));
            self.paired += 1;
        }
    }
}

fn average_ms(sum_us: f64, count: u32) -> Option<f64> {
    (count > 0).then(|| sum_us / f64::from(count) / 1000.0)
}

#[derive(Debug, Clone, Copy)]
struct Shown {
    host_shown_us: Option<u64>,
    on_screen_us: u64,
}

#[derive(Debug, Default)]
struct State {
    /// Since the last reading.
    recent: Sums,
    /// Since the timing changed.
    run: Sums,
    timing: PresentTiming,
    previous: Option<Shown>,
}

/// Filled by the system's callbacks, read by the statistics.
#[derive(Debug, Default)]
pub struct ScreenTimes {
    refresh_us: Option<f64>,
    state: Mutex<State>,
}

impl ScreenTimes {
    pub fn new(display_hz: Option<u32>) -> Self {
        let refresh_us = display_hz.filter(|&hz| hz > 0).map(|hz| 1_000_000.0 / f64::from(hz));
        Self { refresh_us, state: Mutex::default() }
    }

    pub fn record(&self, timing: PresentTiming, frame: &ScreenFrame) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if state.timing != timing {
            self.report(&state);
            *state = State { timing, ..State::default() };
        }
        let previous = state.previous;
        state.recent.add(frame, previous, self.refresh_us);
        state.run.add(frame, previous, self.refresh_us);
        if let Some(on_screen_us) = frame.on_screen_us {
            state.previous = Some(Shown { host_shown_us: frame.host_shown_us, on_screen_us });
        }
    }

    /// Since the last call, and whether these times may not be the screen's. Synced frames are trusted: in
    /// fullscreen, a variable-rate screen has no fixed refresh to compare them with.
    pub fn take(&self) -> (ScreenCounts, bool) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let counts = std::mem::take(&mut state.recent).counts();
        (counts, state.timing != PresentTiming::Synced && counts.is_off_refresh())
    }

    /// At the end of the stream.
    pub fn finish(&self) {
        self.report(&self.state.lock().unwrap_or_else(PoisonError::into_inner));
    }

    fn report(&self, state: &State) {
        let counts = state.run.counts();
        let Some(display_ms) = counts.display_ms.filter(|_| counts.shown >= LEAST_REPORTED) else {
            return;
        };
        let refreshes = self.refresh_us.map(|refresh_us| display_ms * 1000.0 / refresh_us);
        log::info!(
            "Frames to the screen, {:?}: {display_ms:.1} ms after decoding ({refreshes:.2?} refreshes), {:.1?} ms after the host's screen, uneven by {:.1?} ms, {:.2?} on a refresh, {} shown, {} never shown",
            state.timing,
            counts.total_latency_ms,
            counts.unevenness_ms,
            counts.on_refresh,
            counts.shown,
            counts.never_shown
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REFRESH_US: u64 = 10_000;

    fn frame(host_us: u64, on_screen_us: Option<u64>) -> ScreenFrame {
        ScreenFrame { host_shown_us: Some(host_us), decoded_us: host_us + 5_000, on_screen_us }
    }

    #[test]
    fn averages_the_time_to_the_screen_since_the_last_reading() {
        let times = ScreenTimes::new(Some(100));
        times.record(PresentTiming::Synced, &frame(0, Some(20_000)));
        times.record(PresentTiming::Synced, &frame(20_000, None));
        times.record(PresentTiming::Synced, &frame(30_000, Some(60_000)));
        let (counts, _) = times.take();
        assert_eq!((counts.shown, counts.never_shown), (2, 1));
        assert_eq!((counts.display_ms, counts.total_latency_ms), (Some(20.0), Some(25.0)));
        assert_eq!(counts.unevenness_ms, Some(10.0), "30 ms apart on the host, 40 on the client");
        assert_eq!(times.take().0, ScreenCounts::default());
    }

    #[test]
    fn times_off_the_refreshes_are_uncertain_unless_synced() {
        let run = |timing, on_screen: fn(u64) -> u64| {
            let times = ScreenTimes::new(Some(100));
            for index in 0..40 {
                times.record(timing, &frame(index * 25_000, Some(on_screen(index))));
            }
            times.take()
        };
        let on_refresh = |index: u64| (index * 25_000 + 12_000).next_multiple_of(REFRESH_US);
        let off_refresh = |index: u64| index * 25_000 + 7_000 + index * index * 137 % 4_000;
        let (counts, is_uncertain) = run(PresentTiming::Immediate, on_refresh);
        assert_eq!((counts.on_refresh, is_uncertain), (Some(1.0), false));
        assert!(run(PresentTiming::Immediate, off_refresh).1);
        assert!(!run(PresentTiming::Synced, off_refresh).1);
    }

    #[test]
    fn a_still_picture_does_not_count_as_uneven() {
        let times = ScreenTimes::new(Some(100));
        times.record(PresentTiming::Synced, &frame(0, Some(20_000)));
        times.record(PresentTiming::Synced, &frame(900_000, Some(930_000)));
        let (counts, _) = times.take();
        assert_eq!((counts.unevenness_ms, counts.on_refresh), (None, None));
    }

    #[test]
    fn another_timing_starts_over() {
        let times = ScreenTimes::new(None);
        times.record(PresentTiming::Synced, &frame(0, Some(30_000)));
        times.record(PresentTiming::WithWindow, &frame(20_000, Some(40_000)));
        let (counts, _) = times.take();
        assert_eq!((counts.shown, counts.display_ms, counts.unevenness_ms), (1, Some(15.0), None));
    }
}
