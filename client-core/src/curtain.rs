//! What the client shows of the picture while the host's desktop is hidden, frame after frame. The desktop
//! leaves and comes back like a curtain: each window's rectangle first reaches over the whole picture, then
//! draws in until it is the window. No system dependency: tested on Linux, drawn by `macos::render`.

use std::time::{Duration, Instant};

use miroar_protocol::layout::{HostWindow, Layout};
use miroar_protocol::video::Resolution;

/// Also those of the crop's curtain.
pub const CLOSE: Duration = Duration::from_millis(300);
/// Quicker: something new is waiting to be seen.
pub const OPEN: Duration = Duration::from_millis(200);
/// The curtain starts far enough to cover the picture, checked on a grid this fine.
const GRID: u32 = 24;

/// How much of the desktop still shows, from 0 (hidden) to 1.
#[derive(Debug, Clone, Copy)]
struct Motion {
    start: Instant,
    from: f32,
    to: f32,
}

impl Motion {
    fn duration(&self) -> Duration {
        if self.to > self.from { OPEN } else { CLOSE }
    }

    fn progress(&self, now: Instant) -> f32 {
        (now.saturating_duration_since(self.start).as_secs_f32() / self.duration().as_secs_f32()).min(1.0)
    }

    fn value(&self, now: Instant) -> f32 {
        let progress = self.progress(now);
        let eased = progress * progress * (3.0 - 2.0 * progress);
        self.from + (self.to - self.from) * eased
    }
}

/// What to draw of a frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Scene<'a> {
    pub layout: &'a Layout,
    /// Added around each window, in stream pixels.
    pub spread: f32,
    /// Opacity of the whole picture under the windows.
    pub veil: f32,
    /// Opacity of the windows' shadows.
    pub shadow: f32,
}

#[derive(Debug)]
pub struct Curtain {
    size: Resolution,
    /// Fades instead of moving, for those who asked the system for less motion, or without any window.
    is_fading: bool,
    has_started: bool,
    /// The last windows known, until the desktop shows whole again.
    layout: Option<Layout>,
    motion: Option<Motion>,
    is_hidden: bool,
    reach: f32,
}

impl Curtain {
    pub fn new(size: Resolution, is_fading: bool) -> Self {
        Self { size, is_fading, has_started: false, layout: None, motion: None, is_hidden: false, reach: 0.0 }
    }

    /// Follows a new frame. The first one shows as it is: the connection's progress still covers it.
    pub fn follow(&mut self, layout: Option<Layout>, now: Instant) {
        let is_hidden = layout.is_some();
        if layout.is_some() {
            self.layout = layout;
        }
        if self.has_started && is_hidden != self.is_hidden {
            let from = self.openness(now);
            self.motion = Some(Motion { start: now, from, to: if is_hidden { 0.0 } else { 1.0 } });
            self.reach = self.layout.as_ref().map_or(0.0, |layout| reach(&layout.windows, self.size));
        }
        self.has_started = true;
        self.is_hidden = is_hidden;
    }

    /// `None` for the whole picture, drawn without any mask.
    pub fn scene(&mut self, now: Instant) -> Option<Scene<'_>> {
        let openness = self.openness(now);
        if !self.is_moving(now) {
            self.motion = None;
            if !self.is_hidden {
                self.layout = None;
            }
        }
        let layout = self.layout.as_ref()?;
        let is_fading = self.is_fading || layout.windows.is_empty();
        let (spread, veil) = if is_fading { (0.0, openness) } else { (openness * self.reach, 0.0) };
        Some(Scene { layout, spread, veil, shadow: 1.0 - openness })
    }

    /// The last frame is to be drawn again even if the host sends no other.
    pub fn is_moving(&self, now: Instant) -> bool {
        self.motion.is_some_and(|motion| motion.progress(now) < 1.0)
    }

    fn openness(&self, now: Instant) -> f32 {
        match self.motion {
            Some(motion) => motion.value(now),
            None => f32::from(u8::from(!self.is_hidden)),
        }
    }
}

/// The spread from which the windows cover the whole picture.
fn reach(windows: &[HostWindow], size: Resolution) -> f32 {
    let cell = size.width.max(size.height).div_ceil(GRID).max(1);
    let line = |length: u32| (0..=length.div_ceil(cell)).map(move |index| (index * cell).min(length));
    let farthest = line(size.height)
        .flat_map(|y| line(size.width).map(move |x| (x, y)))
        .map(|(x, y)| windows.iter().map(|window| distance(window, x, y)).fold(f32::INFINITY, f32::min))
        .fold(0.0, f32::max);
    if farthest.is_finite() { farthest + cell as f32 / 2.0 } else { 0.0 }
}

/// How much `window` must grow on each side to reach a point, its rounded corners included.
fn distance(window: &HostWindow, x: u32, y: u32) -> f32 {
    let (x, y) = (x as f32, y as f32);
    let beyond = |start: i32, end: i32, value: f32| (start as f32 - value).max(value - end as f32).max(0.0);
    let area = &window.area;
    let farthest = beyond(i32::from(area.x), area.right(), x).max(beyond(i32::from(area.y), area.bottom(), y));
    farthest + f32::from(window.radius)
}

#[cfg(test)]
mod tests {
    use miroar_protocol::layout::Area;

    use super::*;

    const SIZE: Resolution = Resolution::DUAL_FHD;
    const TASKBAR: HostWindow = HostWindow { area: Area { x: 0, y: 1032, width: 3840, height: 48 }, radius: 0 };
    const NOTES: HostWindow = HostWindow { area: Area { x: 400, y: 200, width: 900, height: 600 }, radius: 8 };

    fn layout(windows: &[HostWindow]) -> Layout {
        Layout { windows: windows.to_vec(), cursor: None }
    }

    fn ms(start: Instant, ms: u64) -> Instant {
        start + Duration::from_millis(ms)
    }

    fn is_covered(scene: &Scene, x: u32, y: u32) -> bool {
        scene.layout.windows.iter().any(|window| distance(window, x, y) <= scene.spread + f32::from(window.radius))
    }

    #[test]
    fn without_a_layout_nothing_is_masked() {
        let (mut curtain, now) = (Curtain::new(SIZE, false), Instant::now());
        for elapsed in [0, 10, 500] {
            curtain.follow(None, ms(now, elapsed));
            assert_eq!(curtain.scene(ms(now, elapsed)), None);
        }
        assert!(!curtain.is_moving(now));
    }

    #[test]
    fn a_stream_starts_with_its_desktop_already_hidden() {
        let (mut curtain, now) = (Curtain::new(SIZE, false), Instant::now());
        curtain.follow(Some(layout(&[TASKBAR])), now);
        let scene = curtain.scene(now).unwrap();
        assert_eq!((scene.spread, scene.veil, scene.shadow), (0.0, 0.0, 1.0));
        assert!(!curtain.is_moving(now));
    }

    #[test]
    fn the_curtain_starts_over_the_whole_picture_and_ends_on_the_windows() {
        let (mut curtain, now) = (Curtain::new(SIZE, false), Instant::now());
        curtain.follow(None, now);
        curtain.follow(Some(layout(&[NOTES, TASKBAR])), now);
        let start = curtain.scene(now).unwrap();
        for (x, y) in [(0, 0), (3840, 0), (0, 1080), (3840, 1080), (2600, 517), (1301, 1031)] {
            assert!(is_covered(&start, x, y), "{x} {y} with {}", start.spread);
        }
        assert_eq!(start.shadow, 0.0);
        let first = start.spread;
        let middle = curtain.scene(ms(now, 150)).unwrap().spread;
        assert!(middle > 0.0 && middle < first);
        assert!(curtain.is_moving(ms(now, 299)) && !curtain.is_moving(ms(now, 300)));
        assert_eq!(curtain.scene(ms(now, 300)).unwrap().spread, 0.0);
    }

    #[test]
    fn the_desktop_comes_back_from_the_last_windows_then_unmasked() {
        let (mut curtain, now) = (Curtain::new(SIZE, false), Instant::now());
        curtain.follow(Some(layout(&[NOTES, TASKBAR])), now);
        curtain.follow(None, now);
        assert_eq!(curtain.scene(now).unwrap().spread, 0.0);
        curtain.follow(None, ms(now, 100));
        let scene = curtain.scene(ms(now, 100)).unwrap();
        assert!(scene.spread > 0.0 && scene.layout.windows.len() == 2);
        assert_eq!(curtain.scene(ms(now, 200)), None);
    }

    #[test]
    fn a_change_of_mind_goes_back_from_where_it_is() {
        let (mut curtain, now) = (Curtain::new(SIZE, false), Instant::now());
        curtain.follow(None, now);
        curtain.follow(Some(layout(&[TASKBAR])), now);
        let before = curtain.scene(ms(now, 150)).unwrap().spread;
        curtain.follow(None, ms(now, 150));
        let after = curtain.scene(ms(now, 150)).unwrap().spread;
        assert!((before - after).abs() < 1.0, "{before} {after}");
        assert_eq!(curtain.scene(ms(now, 350)), None);
    }

    #[test]
    fn less_motion_or_no_window_fades() {
        for (is_fading, windows) in [(true, &[NOTES][..]), (false, &[])] {
            let (mut curtain, now) = (Curtain::new(SIZE, is_fading), Instant::now());
            curtain.follow(None, now);
            curtain.follow(Some(layout(windows)), now);
            let scene = curtain.scene(now).unwrap();
            assert_eq!((scene.spread, scene.veil), (0.0, 1.0));
            let veil = curtain.scene(ms(now, 150)).unwrap().veil;
            assert!(veil > 0.0 && veil < 1.0);
            assert_eq!(curtain.scene(ms(now, 300)).unwrap().veil, 0.0);
        }
    }

    #[test]
    fn moving_windows_show_at_once() {
        let (mut curtain, now) = (Curtain::new(SIZE, false), Instant::now());
        curtain.follow(Some(layout(&[NOTES])), now);
        let moved = HostWindow { area: Area { x: 500, ..NOTES.area }, ..NOTES };
        curtain.follow(Some(layout(&[moved])), ms(now, 6));
        assert_eq!(curtain.scene(ms(now, 6)).unwrap().layout.windows, [moved]);
        assert!(!curtain.is_moving(ms(now, 6)));
    }
}
