//! How long before showing an image Windows read where the windows are: it does not say, and it depends on
//! the display's refresh rate. A wrong value leaves a strip of desktop along a window being dragged.
//!
//! The image itself tells. What changed in it ends at a constant distance, the shadow's, from the edge a
//! dragged window moves towards: among the possible delays, the right one keeps that distance steady while
//! the speed changes.

use std::collections::VecDeque;

use miroar_protocol::desktop_tuning::DesktopTuning;
use miroar_protocol::layout::{Area, HostWindow};

use crate::desktop_layout::History;

const STEP_US: u64 = 500;
/// Up to a whole frame of a 60 Hz display.
const CANDIDATES: usize = 35;
const LONGEST_US: u64 = STEP_US * (CANDIDATES as u64 - 1);
/// Until the delay is learnt, with this many times the margin: up to a whole frame of a 100 Hz display.
const UNLEARNT_US: u64 = 5000;
const UNLEARNT_MARGINS: u64 = 3;
const KEPT_SAMPLES: usize = 48;
const NEEDED_SAMPLES: usize = 24;
/// In stream pixels: a slower window says nothing.
const LEAST_MOVE: i32 = 3;
/// In stream pixels, on average: how much less steady the distance is with the worst delay than with the
/// right one.
const LEAST_CONTRAST: f32 = 1.5;
/// And by how many times. Something else changing in the image, such as a video, blurs them all.
const LEAST_RATIO: f32 = 3.0;

type Distances = [f32; CANDIDATES];

#[derive(Debug)]
pub struct ComposeDelay {
    /// `None` until learnt.
    delay_us: Option<u64>,
    samples: VecDeque<Distances>,
    /// The size of the window they are about: another one may have another shadow.
    window: (u16, u16),
}

impl Default for ComposeDelay {
    fn default() -> Self {
        Self { delay_us: None, samples: VecDeque::with_capacity(KEPT_SAMPLES), window: (0, 0) }
    }
}

impl ComposeDelay {
    /// Between which moments the windows of an image shown at `shown_at_us` were read.
    pub fn composed_between(&self, shown_at_us: u64, tuning: &DesktopTuning) -> (u64, u64) {
        let margin_us = u64::from(tuning.motion_margin_us);
        let (delay_us, margin_us) = match self.delay_us {
            Some(delay_us) => (delay_us, margin_us),
            None => (UNLEARNT_US, margin_us * UNLEARNT_MARGINS),
        };
        let delay_us = delay_us.saturating_add_signed(i64::from(tuning.motion_shift_us));
        let (longest, shortest) = (delay_us + margin_us, delay_us.saturating_sub(margin_us));
        (shown_at_us.saturating_sub(longest), shown_at_us.saturating_sub(shortest))
    }

    /// `changed`: everything that is new in the image shown at `shown_at_us`; `width`: the image's.
    pub fn observe(&mut self, history: &History, shown_at_us: u64, changed: &Area, width: u32) {
        let Some((before, now)) = moved_window(history, shown_at_us) else {
            return;
        };
        let is_going_right = now.x > before.x;
        let is_cut = if is_going_right { changed.right() >= width as i32 } else { changed.x <= 0 };
        if is_cut {
            return;
        }
        if self.window != (now.width, now.height) {
            self.window = (now.width, now.height);
            self.samples.clear();
        }
        let mut distances = [0.0; CANDIDATES];
        for (index, distance) in distances.iter_mut().enumerate() {
            let Some(area) = window_like(history.at(shown_at_us - index as u64 * STEP_US), &now) else {
                return;
            };
            let beyond =
                if is_going_right { changed.right() - area.right() } else { i32::from(area.x) - i32::from(changed.x) };
            *distance = beyond as f32;
        }
        if self.samples.len() == KEPT_SAMPLES {
            self.samples.pop_front();
        }
        self.samples.push_back(distances);
        self.settle();
    }

    fn settle(&mut self) {
        if self.samples.len() < NEEDED_SAMPLES {
            return;
        }
        let mut values = Vec::with_capacity(self.samples.len());
        let spreads: Vec<f32> = (0..CANDIDATES)
            .map(|index| {
                values.clear();
                values.extend(self.samples.iter().map(|distances| distances[index]));
                spread(&mut values)
            })
            .collect();
        let (best, least) = spreads.iter().copied().enumerate().min_by(|a, b| a.1.total_cmp(&b.1)).unwrap_or_default();
        let most = spreads.iter().copied().fold(0.0, f32::max);
        let delay_us = best as u64 * STEP_US;
        if most < least * LEAST_RATIO || most - least < LEAST_CONTRAST || self.delay_us == Some(delay_us) {
            return;
        }
        if self.delay_us.is_none_or(|known| delay_us.abs_diff(known) > STEP_US) {
            log::info!("Windows are read {:.1} ms before their image is shown", delay_us as f64 / 1000.0);
        }
        self.delay_us = Some(delay_us);
    }
}

/// The only window that moved sideways lately, before and after.
fn moved_window(history: &History, shown_at_us: u64) -> Option<(Area, Area)> {
    let start = shown_at_us.checked_sub(LONGEST_US)?;
    if !history.reaches(start) {
        return None;
    }
    let (before, now) = (history.at(start)?, history.at(shown_at_us)?);
    if before.len() != now.len() {
        return None;
    }
    let mut moved = before.iter().zip(now).map(|(before, now)| (before.area, now.area)).filter(|(a, b)| a != b);
    let (before, now) = moved.next()?;
    let has_same_size = (before.width, before.height) == (now.width, now.height);
    let distance = (i32::from(now.x) - i32::from(before.x)).abs();
    (has_same_size && distance >= LEAST_MOVE && moved.next().is_none()).then_some((before, now))
}

fn window_like(windows: Option<&[HostWindow]>, area: &Area) -> Option<Area> {
    let mut alike = windows?.iter().map(|window| window.area);
    alike.find(|other| (other.width, other.height) == (area.width, area.height))
}

/// The average distance to the median, which a few odd values leave where it is.
fn spread(values: &mut [f32]) -> f32 {
    values.sort_unstable_by(f32::total_cmp);
    let median = values[values.len() / 2];
    values.iter().map(|value| (value - median).abs()).sum::<f32>() / values.len() as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIDTH: u32 = 3840;
    const SHADOW: i32 = 22;
    const SIZE: (u16, u16) = (900, 600);

    /// Back and forth, at up to 1,900 pixels a second.
    fn hand(time_us: u64) -> i32 {
        1500 + (300.0 * (time_us as f64 / 1e6 * std::f64::consts::TAU).sin()) as i32
    }

    fn area(left: i32, right: i32) -> Area {
        Area { x: left as i16, y: 100, width: (right - left) as u16, height: SIZE.1 }
    }

    /// Drags a window for a second on a 165 Hz display, whose images change in `changed(previous, now)`.
    fn drag(position: fn(u64) -> i32, true_delay_us: u64, changed: impl Fn(i32, i32) -> Area) -> ComposeDelay {
        let (mut history, mut delay) = (History::default(), ComposeDelay::default());
        let (mut next_image, mut previous) = (100_000, position(0));
        for time_us in (0..1_100_000).step_by(1000) {
            let left = position(time_us);
            history.record(time_us, Some(vec![HostWindow { area: area(left, left + i32::from(SIZE.0)), radius: 8 }]));
            if time_us >= next_image {
                let now = position(next_image - true_delay_us);
                delay.observe(&history, next_image, &changed(previous, now), WIDTH);
                previous = now;
                next_image += 6060;
            }
        }
        delay
    }

    fn with_shadow(previous: i32, now: i32) -> Area {
        area(previous.min(now) - SHADOW, previous.max(now) + i32::from(SIZE.0) + SHADOW)
    }

    #[test]
    fn a_dragged_window_tells_the_delay() {
        for true_delay_us in [500, 3000, 6000, 12_000] {
            let found = drag(hand, true_delay_us, with_shadow).delay_us.unwrap();
            assert!(found.abs_diff(true_delay_us) <= 1000, "{found} instead of {true_delay_us}");
        }
    }

    #[test]
    fn nothing_is_learnt_from_what_says_nothing() {
        let whole = |_, _| Area { x: 1, y: 0, width: WIDTH as u16 - 2, height: 1080 };
        assert_eq!(drag(hand, 6000, whole).delay_us, None);
        assert_eq!(drag(|_| 1500, 6000, with_shadow).delay_us, None);
        assert_eq!(drag(|time_us| (time_us / 1000) as i32, 6000, with_shadow).delay_us, None);
    }

    #[test]
    fn the_images_time_gives_the_windows() {
        let (mut delay, mut tuning) = (ComposeDelay::default(), DesktopTuning::default());
        assert_eq!(delay.composed_between(50_000, &tuning), (40_500, 49_500));
        assert_eq!(delay.composed_between(10, &tuning), (0, 0));
        delay.delay_us = Some(6000);
        assert_eq!(delay.composed_between(50_000, &tuning), (42_500, 45_500));
        (tuning.motion_margin_us, tuning.motion_shift_us) = (0, -2000);
        assert_eq!(delay.composed_between(50_000, &tuning), (46_000, 46_000));
    }
}
