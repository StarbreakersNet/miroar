//! Where the host's windows are in the stream, for a client that hides the desktop behind them.
//!
//! Windows tells where its windows are now, while a captured frame shows them where they were when it was
//! composed: [`History`] keeps the last places, to find those of the frame. The system part, which reads
//! the windows, is `windows::window_list`.

use std::collections::VecDeque;

use miroar_protocol::layout::{Area, HostCursor, HostWindow};
use miroar_protocol::video::Resolution;

/// Over a hundred milliseconds of a window being dragged: a frame is never older.
const KEPT_PLACES: usize = 128;

/// In physical pixels of the host's whole desktop.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Bounds {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Bounds {
    pub fn is_empty(&self) -> bool {
        self.left >= self.right || self.top >= self.bottom
    }

    /// The smallest bounds that hold both.
    pub fn around(&self, other: &Self) -> Self {
        Self {
            left: self.left.min(other.left),
            top: self.top.min(other.top),
            right: self.right.max(other.right),
            bottom: self.bottom.max(other.bottom),
        }
    }

    /// Without a border this wide.
    pub fn inside(&self, border: i32) -> Self {
        Self {
            left: self.left + border,
            top: self.top + border,
            right: self.right - border,
            bottom: self.bottom - border,
        }
    }

    /// These bounds, once what they follow went from `before` to `now`.
    pub fn moved(&self, before: &Self, now: &Self) -> Self {
        Self {
            left: self.left + now.left - before.left,
            top: self.top + now.top - before.top,
            right: self.right + now.right - before.right,
            bottom: self.bottom + now.bottom - before.bottom,
        }
    }

    pub fn has_size_of(&self, other: &Self) -> bool {
        self.right - self.left == other.right - other.left && self.bottom - self.top == other.bottom - other.top
    }

    /// The part in both, empty if there is none.
    pub fn common(&self, other: &Self) -> Self {
        Self {
            left: self.left.max(other.left),
            top: self.top.max(other.top),
            right: self.right.min(other.right),
            bottom: self.bottom.min(other.bottom),
        }
    }

    pub fn intersects(&self, other: &Self) -> bool {
        !self.common(other).is_empty()
    }

    pub fn contains(&self, other: &Self) -> bool {
        self.common(other) == *other
    }
}

/// A snapped window touches two edges of its display, or more, and loses its rounded corners.
pub fn is_snapped(window: &Bounds, work_area: &Bounds) -> bool {
    let touched = [
        window.left == work_area.left,
        window.top == work_area.top,
        window.right == work_area.right,
        window.bottom == work_area.bottom,
    ];
    touched.into_iter().filter(|is_touched| *is_touched).count() >= 2
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DesktopWindow {
    pub bounds: Bounds,
    /// Of its rounded corners, 0 for square ones.
    pub radius: u32,
}

/// Brings the desktop's coordinates to the stream's: the captured display's, reduced if asked.
#[derive(Debug, Clone, Copy)]
pub struct Projection {
    display: Bounds,
    scale_x: f64,
    scale_y: f64,
}

impl Projection {
    pub fn new(display: Bounds, stream: Resolution) -> Self {
        let scale = |stream: u32, start: i32, end: i32| f64::from(stream) / f64::from((end - start).max(1));
        Self {
            display,
            scale_x: scale(stream.width, display.left, display.right),
            scale_y: scale(stream.height, display.top, display.bottom),
        }
    }

    /// Whole stream pixels, those shared with the desktop around left out.
    pub fn area(&self, bounds: &Bounds) -> Area {
        let (left, right) =
            inner_pixels(self.scale_x, bounds.left - self.display.left, bounds.right - self.display.left);
        let (top, bottom) = inner_pixels(self.scale_y, bounds.top - self.display.top, bounds.bottom - self.display.top);
        Area { x: left, y: top, width: length(left, right), height: length(top, bottom) }
    }

    /// The windows seen on the display, those another one hides left out.
    pub fn windows(&self, desktop: &[DesktopWindow]) -> Vec<HostWindow> {
        let mut windows: Vec<HostWindow> = Vec::new();
        for window in desktop.iter().filter(|window| window.bounds.intersects(&self.display)) {
            let area = self.area(&window.bounds);
            let radius = (f64::from(window.radius) * self.scale_x).round().min(f64::from(u8::MAX)) as u8;
            if area.width > 0 && area.height > 0 && !windows.iter().any(|front| front.covers(&area)) {
                windows.push(HostWindow { area, radius });
            }
        }
        windows
    }
}

fn inner_pixels(scale: f64, start: i32, end: i32) -> (i16, i16) {
    // A whole number of pixels stays one, whatever the scale's rounding.
    const TOLERANCE: f64 = 1e-6;
    let start = (f64::from(start) * scale - TOLERANCE).ceil();
    let end = (f64::from(end) * scale + TOLERANCE).floor();
    (start as i16, end as i16)
}

fn length(start: i16, end: i16) -> u16 {
    u16::try_from(i32::from(end) - i32::from(start)).unwrap_or(0)
}

/// The pointer, unless a window already shows all of it.
pub fn cursor_in_the_open(cursor: HostCursor, windows: &[HostWindow]) -> Option<HostCursor> {
    (!windows.iter().any(|window| window.covers(&cursor.area))).then_some(cursor)
}

/// The desktop's windows over the last moments; `None` when they are unknown, and the whole picture shows.
#[derive(Debug, Default)]
pub struct History {
    places: VecDeque<(u64, Option<Vec<HostWindow>>)>,
}

impl History {
    /// `at_us` on the server clock.
    pub fn record(&mut self, at_us: u64, windows: Option<Vec<HostWindow>>) {
        if self.places.back().is_some_and(|(_, last)| *last == windows) {
            return;
        }
        if self.places.len() == KEPT_PLACES {
            self.places.pop_front();
        }
        self.places.push_back((at_us, windows));
    }

    /// The windows read last before `time_us`.
    pub fn at(&self, time_us: u64) -> Option<&[HostWindow]> {
        let earlier = self.places.iter().rev().find(|(at_us, _)| *at_us <= time_us);
        earlier.or_else(|| self.places.front())?.1.as_deref()
    }

    /// What the windows kept covering between the two moments: wherever an image caught a moving one, none of
    /// the desktop shows along its edges.
    pub fn covered(&self, from_us: u64, to_us: u64) -> Option<Vec<HostWindow>> {
        let mut covered = self.at(to_us)?.to_vec();
        let between = self.places.iter().filter(|(at_us, _)| (from_us..=to_us).contains(at_us));
        let places = between.filter_map(|(_, windows)| windows.as_deref()).chain(self.at(from_us));
        // With another number of windows, they are no longer in the same places in the list.
        for windows in places.filter(|windows| windows.len() == self.at(to_us).map_or(0, <[_]>::len)) {
            for (kept, other) in covered.iter_mut().zip(windows) {
                kept.area = common_area(&kept.area, &other.area).unwrap_or(kept.area);
            }
        }
        Some(covered)
    }

    /// Whether [`Self::at`] knows where the windows were at `time_us`.
    pub fn reaches(&self, time_us: u64) -> bool {
        self.places.front().is_some_and(|(at_us, _)| *at_us <= time_us)
    }

    pub fn latest(&self) -> Option<&[HostWindow]> {
        self.places.back()?.1.as_deref()
    }
}

fn common_area(one: &Area, other: &Area) -> Option<Area> {
    let (x, y) = (one.x.max(other.x), one.y.max(other.y));
    let width = u16::try_from(one.right().min(other.right()) - i32::from(x)).ok()?;
    let height = u16::try_from(one.bottom().min(other.bottom()) - i32::from(y)).ok()?;
    (width > 0 && height > 0).then_some(Area { x, y, width, height })
}

#[cfg(test)]
mod tests {
    use miroar_protocol::layout::CursorMask;

    use super::*;

    const DISPLAY: Bounds = Bounds { left: 1920, top: 0, right: 5760, bottom: 1080 };

    fn window(left: i32, top: i32, right: i32, bottom: i32) -> DesktopWindow {
        DesktopWindow { bounds: Bounds { left, top, right, bottom }, radius: 8 }
    }

    fn area(x: i16, y: i16, width: u16, height: u16) -> Area {
        Area { x, y, width, height }
    }

    #[test]
    fn windows_are_placed_on_the_captured_display() {
        let projection = Projection::new(DISPLAY, Resolution::DUAL_FHD);
        let desktop = [window(2020, 50, 3020, 650), window(100, 100, 900, 900), window(1800, 900, 2000, 1200)];
        let areas: Vec<Area> = projection.windows(&desktop).iter().map(|window| window.area).collect();
        assert_eq!(areas, [area(100, 50, 1000, 600), area(-120, 900, 200, 300)]);
    }

    #[test]
    fn bounds_follow_the_window_they_belong_to() {
        let (frame, shown) = (window(93, 0, 507, 307).bounds, window(100, 0, 500, 300).bounds);
        assert_eq!(shown.moved(&frame, &window(113, 5, 547, 322).bounds), window(120, 5, 540, 315).bounds);
        assert_eq!(shown.inside(2), window(102, 2, 498, 298).bounds);
        assert_eq!(shown.around(&frame), frame);
        assert!(!shown.has_size_of(&frame) && shown.has_size_of(&window(0, 50, 400, 350).bounds));
    }

    #[test]
    fn a_moving_window_keeps_what_it_covered_all_along() {
        let still = HostWindow { area: area(2000, 0, 500, 500), radius: 8 };
        let moving = |x, y| vec![HostWindow { area: area(x, y, 800, 600), radius: 8 }, still];
        let mut history = History::default();
        history.record(1000, Some(moving(100, 50)));
        history.record(2000, Some(moving(110, 45)));
        history.record(3000, Some(moving(130, 40)));
        history.record(4000, Some(moving(160, 40)));
        let covered = |from_us, to_us| history.covered(from_us, to_us).unwrap();
        assert_eq!(covered(1500, 3500)[0].area, area(130, 50, 770, 590));
        assert_eq!((covered(1500, 3500)[1], covered(4000, 9000)), (still, moving(160, 40)));
        history.record(5000, Some(vec![still]));
        assert_eq!(history.covered(3000, 5000).unwrap(), [still]);
        history.record(6000, None);
        assert_eq!(history.covered(3000, 6000), None);
    }

    #[test]
    fn a_window_against_two_edges_is_snapped() {
        let work_area = Bounds { bottom: 1032, ..DISPLAY };
        let is_snapped = |left, top, right, bottom| is_snapped(&Bounds { left, top, right, bottom }, &work_area);
        assert!(
            is_snapped(1920, 0, 3840, 1032) && is_snapped(3840, 516, 5760, 1032) && is_snapped(3200, 0, 4480, 1032)
        );
        assert!(!is_snapped(2000, 0, 3000, 600) && !is_snapped(2000, 100, 3000, 600));
    }

    #[test]
    fn a_reduced_stream_leaves_out_the_pixels_shared_with_the_desktop() {
        let projection = Projection::new(DISPLAY, Resolution { width: 1920, height: 540 });
        assert_eq!(projection.area(&window(2021, 51, 3020, 650).bounds), area(51, 26, 499, 299));
        assert_eq!(projection.windows(&[window(2020, 50, 3020, 650)])[0].radius, 4);
        let third = Projection::new(DISPLAY, Resolution { width: 1280, height: 360 });
        assert_eq!(third.area(&DISPLAY), area(0, 0, 1280, 360));
    }

    #[test]
    fn a_window_behind_another_is_left_out() {
        let projection = Projection::new(DISPLAY, Resolution::DUAL_FHD);
        let maximized = DesktopWindow { radius: 0, ..window(1920, 0, 5760, 1032) };
        let taskbar = DesktopWindow { radius: 0, ..window(1920, 1032, 5760, 1080) };
        let windows = projection.windows(&[taskbar, maximized, window(2020, 50, 3020, 650)]);
        assert_eq!(windows.len(), 2);
        assert_eq!(projection.windows(&[window(2020, 50, 3020, 650), maximized]).len(), 2);
    }

    #[test]
    fn the_pointer_is_told_only_out_of_the_windows() {
        let windows = Projection::new(DISPLAY, Resolution::DUAL_FHD).windows(&[window(2020, 50, 3020, 650)]);
        let cursor = |x| HostCursor { area: area(x, 100, 32, 32), mask: CursorMask::new(1, 1, [255]).unwrap() };
        assert_eq!(cursor_in_the_open(cursor(500), &windows), None);
        assert!(cursor_in_the_open(cursor(1080), &windows).is_some());
        assert!(cursor_in_the_open(cursor(2000), &windows).is_some());
    }

    #[test]
    fn a_frame_finds_the_windows_it_was_composed_with() {
        let mut history = History::default();
        assert_eq!(history.at(5), None);
        for (at_us, left) in [(100, 2000), (200, 2010), (300, 2010), (400, 2020)] {
            history.record(at_us, Some(vec![HostWindow { area: area(left, 0, 100, 100), radius: 8 }]));
        }
        let left_at = |time_us| history.at(time_us).unwrap()[0].area.x;
        assert_eq!([50, 100, 199, 200, 399, 400, 900].map(left_at), [2000, 2000, 2000, 2010, 2010, 2020, 2020]);
        assert_eq!(history.latest().unwrap()[0].area.x, 2020);
        history.record(500, None);
        assert_eq!((history.at(600), history.latest()), (None, None));
        assert!(history.at(450).is_some());
    }

    #[test]
    fn the_history_is_bounded() {
        let mut history = History::default();
        for index in 0..200 {
            history.record(index, Some(vec![HostWindow { area: area(index as i16, 0, 100, 100), radius: 8 }]));
        }
        assert_eq!(history.places.len(), KEPT_PLACES);
        assert_eq!(history.at(0).unwrap()[0].area.x, 72);
        assert!(history.reaches(72) && !history.reaches(71));
    }
}
