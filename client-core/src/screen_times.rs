//! When frames reached the client's screen: what that adds to the latency, and how evenly it goes.
//!
//! A frame can only change on a fixed-rate screen at a refresh. Times that do not fall a whole number of
//! refreshes apart are therefore not those of the screen, whatever the system says: the logs tell their share.

use std::sync::{Mutex, PoisonError};

/// Two frames further apart than this say nothing about the pace: the host's picture stood still, or the
/// window was hidden.
const LONGEST_INTERVAL_US: u64 = 100_000;
/// Share of a refresh within which an interval counts as a whole number of them.
const REFRESH_TOLERANCE: f64 = 0.1;
const LEAST_INTERVALS: u32 = 10;
/// Shorter runs are not worth a line in the logs.
const LEAST_REPORTED: u32 = 30;

/// A frame the display is done with, on the client clock (`now_us`).
#[derive(Debug, Clone, Copy)]
pub struct ScreenFrame {
    pub host_shown_us: Option<u64>,
    pub decoded_us: u64,
    /// `None` if the screen never showed it.
    pub on_screen_us: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ScreenCounts {
    pub shown: u32,
    /// Never shown because a newer one took their place at the same refresh.
    pub skipped: u32,
    /// Never shown for longer than that: the window was hidden.
    pub hidden: u32,
    /// From decoded to on screen.
    pub display_ms: Option<f64>,
    /// From shown on the host to on screen.
    pub total_latency_ms: Option<f64>,
    /// How far the time between two frames is from what it was on the host.
    pub unevenness_ms: Option<f64>,
    /// Share of the intervals that are a whole number of refreshes.
    pub on_refresh: Option<f64>,
}

#[derive(Debug, Clone, Copy, Default)]
struct Sums {
    shown: u32,
    skipped: u32,
    hidden: u32,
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
            skipped: self.skipped,
            hidden: self.hidden,
            display_ms: average_ms(self.display_us as f64, self.shown),
            total_latency_ms: average_ms(self.total_us as f64, self.totals),
            unevenness_ms: average_ms(self.uneven_us as f64, self.paired),
            on_refresh: (self.intervals >= LEAST_INTERVALS)
                .then(|| f64::from(self.on_refresh) / f64::from(self.intervals)),
        }
    }

    /// `missing`: how many the screen never showed since `previous`.
    fn add(&mut self, frame: ShownFrame, previous: Option<ShownFrame>, missing: u32, refresh_us: Option<f64>) {
        let on_screen_us = frame.on_screen_us;
        self.shown += 1;
        self.display_us += on_screen_us.saturating_sub(frame.decoded_us);
        if let Some(host_us) = frame.host_shown_us {
            self.total_us += on_screen_us as i64 - host_us as i64;
            self.totals += 1;
        }
        let interval_us = previous.map(|previous| on_screen_us.saturating_sub(previous.on_screen_us));
        let (Some(previous), Some(interval_us @ 1..=LONGEST_INTERVAL_US)) = (previous, interval_us) else {
            self.hidden += missing;
            return;
        };
        self.skipped += missing;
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
struct ShownFrame {
    host_shown_us: Option<u64>,
    decoded_us: u64,
    on_screen_us: u64,
}

#[derive(Debug, Default)]
struct State {
    /// Since the last reading.
    recent: Sums,
    /// Since the stream started.
    run: Sums,
    previous: Option<ShownFrame>,
    /// Never shown since then.
    missing: u32,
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

    pub fn record(&self, frame: &ScreenFrame) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(on_screen_us) = frame.on_screen_us else {
            state.missing += 1;
            return;
        };
        let shown = ShownFrame { host_shown_us: frame.host_shown_us, decoded_us: frame.decoded_us, on_screen_us };
        let (previous, missing) = (state.previous.replace(shown), std::mem::take(&mut state.missing));
        state.recent.add(shown, previous, missing, self.refresh_us);
        state.run.add(shown, previous, missing, self.refresh_us);
    }

    /// Since the last call.
    pub fn take(&self) -> ScreenCounts {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        std::mem::take(&mut state.recent).counts()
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
            "Frames to the screen: {display_ms:.1} ms after decoding ({refreshes:.2?} refreshes), {:.1?} ms after the host's screen, uneven by {:.1?} ms, {:.2?} on a refresh, {} shown, {} skipped, {} while hidden",
            counts.total_latency_ms,
            counts.unevenness_ms,
            counts.on_refresh,
            counts.shown,
            counts.skipped,
            counts.hidden + state.missing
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
        times.record(&frame(0, Some(20_000)));
        times.record(&frame(20_000, None));
        times.record(&frame(30_000, Some(60_000)));
        let counts = times.take();
        assert_eq!((counts.shown, counts.skipped, counts.hidden), (2, 1, 0));
        assert_eq!((counts.display_ms, counts.total_latency_ms), (Some(20.0), Some(25.0)));
        assert_eq!(counts.unevenness_ms, Some(10.0), "30 ms apart on the host, 40 on the client");
        assert_eq!(times.take(), ScreenCounts::default());
    }

    #[test]
    fn tells_the_share_of_times_on_a_refresh() {
        let share = |on_screen: fn(u64) -> u64| {
            let times = ScreenTimes::new(Some(100));
            for index in 0..40 {
                times.record(&frame(index * 25_000, Some(on_screen(index))));
            }
            times.take().on_refresh.unwrap()
        };
        assert_eq!(share(|index| (index * 25_000 + 12_000).next_multiple_of(REFRESH_US)), 1.0);
        assert!(share(|index| index * 25_000 + 7_000 + index * index * 137 % 4_000) < 0.5);
    }

    #[test]
    fn a_still_picture_does_not_count_as_uneven() {
        let times = ScreenTimes::new(Some(100));
        times.record(&frame(0, Some(20_000)));
        times.record(&frame(900_000, Some(930_000)));
        let counts = times.take();
        assert_eq!((counts.unevenness_ms, counts.on_refresh), (None, None));
    }

    #[test]
    fn frames_sent_to_a_hidden_window_are_not_skipped_ones() {
        let times = ScreenTimes::new(Some(100));
        times.record(&frame(0, Some(20_000)));
        for index in 1..60 {
            times.record(&frame(index * 10_000, None));
        }
        times.record(&frame(600_000, Some(620_000)));
        times.record(&frame(610_000, None));
        times.record(&frame(620_000, Some(640_000)));
        let counts = times.take();
        assert_eq!((counts.shown, counts.skipped, counts.hidden), (3, 1, 59));
    }
}
