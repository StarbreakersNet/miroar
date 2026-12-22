//! When the black bars a game leaves on the left and right of the screen are hidden.
//!
//! A wrong crop hides a part of a game, so the bars must be exactly black, symmetric, around a
//! picture of a known format, lit along its edges, and stay so for a while. Coming back needs no
//! proof: anything lit in a hidden bar (a notification) shows the whole picture at once, and the
//! next crop is slower to come, until another window comes to the front.
//!
//! [`crate::media::VideoStream::scan_sides`] measures the picture; everything here is plain logic.

use std::ops::RangeInclusive;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use miroar_protocol::crop::{Crop, CropRequest};
use miroar_protocol::video::Resolution;

/// Horizontal bands of a [`SideScan`], from top to bottom.
pub const BANDS: usize = 30;

/// Formats games and films are made in: 5:4, 4:3, 3:2, 16:10, 16:9, and the three "21:9".
const RATIOS: [(u32, u32); 8] = [(5, 4), (4, 3), (3, 2), (16, 10), (16, 9), (64, 27), (43, 18), (12, 5)];
const RATIO_TOLERANCE: u32 = 4;
const SYMMETRY_TOLERANCE: u32 = 2;
/// A band is lit along the edge of the picture when it is at most this far from it.
const EDGE_TOLERANCE: u32 = 4;
const MIN_SIDE: u32 = 40;
const FIRST_PATIENCE: Duration = Duration::from_millis(1500);
const PATIENCE_GROWTH: u32 = 3;
const MAX_PATIENCE: Duration = Duration::from_secs(30);
/// Something new in a bar reaches further than what was already there by at least this much.
const NEW_CONTENT: u32 = 40;
/// The Start menu or the task switcher comes to the front for a moment without the game changing.
const FOREGROUND_HOLD: Duration = Duration::from_secs(2);

/// How black the sides of one frame are, in stream pixels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SideScan {
    /// Black pixels before the first lit one from the left, band by band; at least the picture's
    /// width when the band is all black.
    pub left: [u32; BANDS],
    pub right: [u32; BANDS],
    /// Identifies the window in front on the captured display, `None` when there is none.
    pub window: Option<u64>,
}

/// How often the picture must be scanned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanPace {
    /// Enough to notice bars that stay.
    Slow,
    /// Something may appear in a hidden bar.
    EveryFrame,
}

/// The bars of one stream, shared between its encoding thread, which feeds the scans, and the
/// control channel, which receives the client's requests.
pub struct CropWatch {
    state: Mutex<State>,
    on_change: Box<dyn Fn(Crop) + Send + Sync>,
}

impl CropWatch {
    /// `on_change` receives every crop after the whole picture the stream starts with.
    pub fn new(size: Resolution, request: CropRequest, on_change: Box<dyn Fn(Crop) + Send + Sync>) -> Self {
        Self { state: Mutex::new(State::new(size, request)), on_change }
    }

    pub fn request(&self, request: CropRequest) {
        self.update(|state| state.request(request));
    }

    /// `scan`: `None` when the picture has not changed since the last one.
    pub fn observe(&self, scan: Option<SideScan>, now: Instant) -> ScanPace {
        self.update(|state| {
            state.observe(scan, now);
            state.pace()
        })
    }

    /// The change leaves under the lock, so that the client gets them in order.
    fn update<T>(&self, change: impl FnOnce(&mut State) -> T) -> T {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let before = state.crop();
        let result = change(&mut state);
        let after = state.crop();
        if after != before {
            log::info!("Hiding {} pixels on each side, last bars found: {}", after.side, after.found);
            (self.on_change)(after);
        }
        result
    }
}

struct State {
    size: Resolution,
    is_automatic: bool,
    automatic: Automatic,
    manual: Option<Manual>,
    foreground: Foreground,
    scan: Option<SideScan>,
    observed_at: Option<Instant>,
}

impl State {
    fn new(size: Resolution, request: CropRequest) -> Self {
        let mut state = Self {
            size,
            is_automatic: false,
            automatic: Automatic::new(size),
            manual: None,
            foreground: Foreground::default(),
            scan: None,
            observed_at: None,
        };
        state.request(request);
        state
    }

    fn request(&mut self, request: CropRequest) {
        self.is_automatic = request.is_automatic;
        let side = request.side.filter(|side| side.saturating_mul(2) < self.size.width);
        self.manual = side.map(|side| Manual::new(side, self.scan.as_ref()));
    }

    fn observe(&mut self, scan: Option<SideScan>, now: Instant) {
        let elapsed = self.observed_at.replace(now).map_or(Duration::ZERO, |last| now.duration_since(last));
        self.scan = scan.or_else(|| self.scan.take());
        let Some(scan) = &self.scan else {
            return;
        };
        if self.foreground.has_changed(scan.window, elapsed) {
            self.automatic.patience = Patience::new(FIRST_PATIENCE);
            self.manual = None;
        }
        self.automatic.observe(scan, elapsed);
        if let Some(manual) = &mut self.manual {
            manual.observe(scan, elapsed);
        }
    }

    fn crop(&self) -> Crop {
        let side = match &self.manual {
            Some(manual) => manual.shown_side(),
            None if self.is_automatic => self.automatic.side,
            None => 0,
        };
        Crop { side, found: self.automatic.found }
    }

    fn pace(&self) -> ScanPace {
        let is_watching_manual = self.manual.as_ref().is_some_and(|manual| manual.side > 0);
        if is_watching_manual || self.automatic.side > 0 { ScanPace::EveryFrame } else { ScanPace::Slow }
    }
}

/// How long the bars must last before they are hidden, longer after each return to the whole picture.
struct Patience(Duration);

impl Patience {
    fn new(first: Duration) -> Self {
        Self(first.min(MAX_PATIENCE))
    }

    fn grow(&mut self) {
        self.0 = (self.0 * PATIENCE_GROWTH).min(MAX_PATIENCE);
    }
}

/// Follows the bars by itself, whether or not the client shows the result: the button needs to
/// know them too.
struct Automatic {
    size: Resolution,
    side: u32,
    found: u32,
    candidate: Option<Candidate>,
    patience: Patience,
}

struct Candidate {
    side: u32,
    seen_for: Duration,
    /// Bands lit along the picture's edges at some point: a dark scene does not light them all at once.
    left: [bool; BANDS],
    right: [bool; BANDS],
}

impl Automatic {
    fn new(size: Resolution) -> Self {
        Self { size, side: 0, found: 0, candidate: None, patience: Patience::new(FIRST_PATIENCE) }
    }

    fn observe(&mut self, scan: &SideScan, elapsed: Duration) {
        let (left, right) = (nearest(&scan.left), nearest(&scan.right));
        let is_black = left >= self.size.width;
        if is_black {
            return;
        }
        if self.side > 0 {
            if left.min(right) + SYMMETRY_TOLERANCE < self.side {
                self.side = 0;
                self.candidate = None;
                self.patience.grow();
            }
            return;
        }
        self.follow_candidate(scan, left, right, elapsed);
        if let Some(candidate) = self.candidate.take_if(|candidate| candidate.is_proven(self.patience.0)) {
            self.side = candidate.side;
            self.found = candidate.side;
        }
    }

    /// A darker scene, which lights less than the candidate's picture, neither confirms nor denies it.
    fn follow_candidate(&mut self, scan: &SideScan, left: u32, right: u32, elapsed: Duration) {
        let is_symmetric = left.abs_diff(right) <= SYMMETRY_TOLERANCE && left.min(right) >= MIN_SIDE;
        let held = self.candidate.as_mut().filter(|candidate| left.min(right) + SYMMETRY_TOLERANCE >= candidate.side);
        if let Some(candidate) = held {
            if is_symmetric && left.abs_diff(candidate.side) <= SYMMETRY_TOLERANCE {
                candidate.seen_for += elapsed;
                candidate.light(scan, left, right);
            }
        } else if is_symmetric && self.is_known_format(self.size.width - left - right) {
            let mut candidate = Candidate {
                side: left.min(right),
                seen_for: Duration::ZERO,
                left: [false; BANDS],
                right: [false; BANDS],
            };
            candidate.light(scan, left, right);
            self.candidate = Some(candidate);
        } else {
            self.candidate = None;
        }
    }

    fn is_known_format(&self, width: u32) -> bool {
        RATIOS.iter().any(|(across, down)| (self.size.height * across / down).abs_diff(width) <= RATIO_TOLERANCE)
    }
}

impl Candidate {
    fn light(&mut self, scan: &SideScan, left: u32, right: u32) {
        for band in 0..BANDS {
            self.left[band] |= scan.left[band] <= left + EDGE_TOLERANCE;
            self.right[band] |= scan.right[band] <= right + EDGE_TOLERANCE;
        }
    }

    fn is_proven(&self, patience: Duration) -> bool {
        let is_edge = |bands: &[bool; BANDS]| bands.iter().filter(|&&is_lit| is_lit).count() * 2 >= BANDS;
        self.seen_for >= patience && is_edge(&self.left) && is_edge(&self.right)
    }
}

/// Asked by the client's button: what was already in the bars stays hidden, anything new shows.
struct Manual {
    side: u32,
    reference: Option<SideScan>,
    /// Time since the bars hold nothing new; `None` while the crop is shown.
    clear_for: Option<Duration>,
    patience: Patience,
}

impl Manual {
    fn new(side: u32, scan: Option<&SideScan>) -> Self {
        let patience = Patience::new(FIRST_PATIENCE * PATIENCE_GROWTH);
        Self { side, reference: scan.cloned(), clear_for: None, patience }
    }

    fn shown_side(&self) -> u32 {
        if self.clear_for.is_none() { self.side } else { 0 }
    }

    fn observe(&mut self, scan: &SideScan, elapsed: Duration) {
        let reference = self.reference.get_or_insert_with(|| scan.clone());
        let has_new = has_new_content(&scan.left, &reference.left, self.side)
            || has_new_content(&scan.right, &reference.right, self.side);
        self.clear_for = match self.clear_for {
            _ if has_new => Some(Duration::ZERO),
            Some(clear_for) if clear_for + elapsed >= self.patience.0 => {
                self.patience.grow();
                None
            }
            Some(clear_for) => Some(clear_for + elapsed),
            None => None,
        };
    }
}

fn has_new_content(lit: &[u32; BANDS], reference: &[u32; BANDS], side: u32) -> bool {
    (0..BANDS).any(|band| {
        let was_there = nearest(&reference[neighbors(band)]);
        lit[band] + SYMMETRY_TOLERANCE < side && lit[band].saturating_add(NEW_CONTENT) < was_there
    })
}

fn neighbors(band: usize) -> RangeInclusive<usize> {
    band.saturating_sub(1)..=(band + 1).min(BANDS - 1)
}

fn nearest(bands: &[u32]) -> u32 {
    bands.iter().copied().min().unwrap_or(u32::MAX)
}

/// The window in front, once it stays there.
#[derive(Default)]
struct Foreground {
    current: Option<u64>,
    next: Option<(u64, Duration)>,
}

impl Foreground {
    fn has_changed(&mut self, window: Option<u64>, elapsed: Duration) -> bool {
        let Some(window) = window else {
            return false;
        };
        let Some(current) = self.current else {
            self.current = Some(window);
            return false;
        };
        self.next = match self.next {
            _ if window == current => None,
            Some((next, held)) if next == window => Some((next, held + elapsed)),
            _ => Some((window, Duration::ZERO)),
        };
        let has_changed = self.next.is_some_and(|(_, held)| held >= FOREGROUND_HOLD);
        if has_changed {
            self.current = Some(window);
            self.next = None;
        }
        has_changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: Resolution = Resolution::DUAL_FHD;
    const TICK: Duration = Duration::from_millis(100);
    const GAME: Lit = Lit { x: 960..2880, y: 0..1080 };
    const WHOLE: Lit = Lit { x: 0..3840, y: 0..1080 };
    const NOTIFICATION: Lit = Lit { x: 3480..3830, y: 960..1070 };
    const COUNTER: Lit = Lit { x: 8..120, y: 8..40 };

    #[derive(Clone)]
    struct Lit {
        x: std::ops::Range<u32>,
        y: std::ops::Range<u32>,
    }

    fn scan(window: u64, picture: &[Lit]) -> SideScan {
        let mut scan = SideScan { left: [u32::MAX; BANDS], right: [u32::MAX; BANDS], window: Some(window) };
        for (band, (left, right)) in scan.left.iter_mut().zip(&mut scan.right).enumerate() {
            let (top, bottom) = (band as u32 * 36, (band as u32 + 1) * 36);
            for lit in picture.iter().filter(|lit| lit.y.start < bottom && lit.y.end > top) {
                *left = (*left).min(lit.x.start);
                *right = (*right).min(SIZE.width - lit.x.end);
            }
        }
        scan
    }

    struct Host {
        state: State,
        now: Instant,
        window: u64,
    }

    impl Host {
        fn new(is_automatic: bool) -> Self {
            let state = State::new(SIZE, CropRequest { is_automatic, side: None });
            Self { state, now: Instant::now(), window: 1 }
        }

        /// Shows `picture` for `seconds`; returns the width hidden on each side at the end.
        fn show(&mut self, seconds: f64, picture: &[Lit]) -> u32 {
            for _ in 0..(seconds * 10.0).round() as u32 {
                self.now += TICK;
                self.state.observe(Some(scan(self.window, picture)), self.now);
            }
            self.state.crop().side
        }

        fn ask(&mut self, side: u32) -> u32 {
            let is_automatic = self.state.is_automatic;
            self.state.request(CropRequest { is_automatic, side: Some(side) });
            self.state.crop().side
        }
    }

    #[test]
    fn hides_the_bars_of_a_game_once_they_last() {
        let mut host = Host::new(true);
        assert_eq!(host.show(1.4, &[GAME]), 0);
        assert_eq!(host.show(0.4, &[GAME]), 960);
        assert_eq!(host.state.crop(), Crop { side: 960, found: 960 });
    }

    #[test]
    fn a_still_picture_counts_as_time() {
        let mut host = Host::new(true);
        host.show(0.1, &[GAME]);
        host.state.observe(None, host.now + Duration::from_secs(2));
        assert_eq!(host.state.crop().side, 960);
    }

    #[test]
    fn a_notification_shows_at_once_and_delays_the_next_crop() {
        let mut host = Host::new(true);
        host.show(5.0, &[GAME]);
        assert_eq!(host.show(0.1, &[GAME, NOTIFICATION]), 0);
        host.show(5.0, &[GAME, NOTIFICATION]);
        assert_eq!(host.show(4.0, &[GAME]), 0);
        assert_eq!(host.show(1.0, &[GAME]), 960);
        host.show(1.0, &[WHOLE]);
        assert_eq!(host.show(13.0, &[GAME]), 0);
        assert_eq!(host.show(1.0, &[GAME]), 960);
    }

    #[test]
    fn another_game_starts_with_the_first_patience() {
        let mut host = Host::new(true);
        host.show(5.0, &[GAME]);
        host.show(3.0, &[WHOLE]);
        host.window = 2;
        host.show(3.0, &[WHOLE]);
        assert_eq!(host.show(2.0, &[GAME]), 960);
    }

    #[test]
    fn only_bars_around_a_known_format_are_hidden() {
        for picture in [
            Lit { x: 900..2940, y: 0..1080 },
            Lit { x: 960..3000, y: 0..1080 },
            Lit { x: 960..2880, y: 300..700 },
            Lit { x: 0..3840, y: 140..940 },
        ] {
            assert_eq!(Host::new(true).show(60.0, &[picture]), 0);
        }
        let four_thirds = Lit { x: 1200..2640, y: 0..1080 };
        assert_eq!(Host::new(true).show(2.0, &[four_thirds]), 1200);
    }

    #[test]
    fn dark_moments_change_nothing() {
        let mut host = Host::new(true);
        let dark = [Lit { x: 1500..2000, y: 300..500 }];
        host.show(1.0, &[GAME]);
        assert_eq!(host.show(20.0, &dark), 0);
        assert_eq!(host.show(1.0, &[GAME]), 960);
        assert_eq!(host.show(20.0, &[]), 960);
        assert_eq!(host.show(20.0, &dark), 960);
    }

    #[test]
    fn a_counter_in_a_bar_stops_the_automatic_crop_not_the_button() {
        let mut host = Host::new(true);
        assert_eq!(host.show(60.0, &[GAME, COUNTER]), 0);
        assert_eq!(host.ask(960), 960);
        assert_eq!(host.show(10.0, &[GAME, COUNTER]), 960);
        let wider = Lit { x: 4..130, ..COUNTER };
        assert_eq!(host.show(1.0, &[GAME, wider]), 960);
        assert_eq!(host.show(0.1, &[GAME, COUNTER, NOTIFICATION]), 0);
        assert_eq!(host.show(4.0, &[GAME, COUNTER]), 0);
        assert_eq!(host.show(1.0, &[GAME, COUNTER]), 960);
    }

    #[test]
    fn a_choice_by_hand_lasts_until_another_game() {
        let mut host = Host::new(true);
        host.show(5.0, &[GAME]);
        assert_eq!(host.ask(0), 0);
        assert_eq!(host.show(60.0, &[GAME]), 0);
        host.window = 2;
        assert_eq!(host.show(1.0, &[GAME]), 0);
        host.window = 1;
        assert_eq!(host.show(5.0, &[GAME]), 0);
        host.window = 2;
        assert_eq!(host.show(3.0, &[GAME]), 960);
    }

    #[test]
    fn without_the_setting_the_bars_are_only_found_for_the_button() {
        let mut host = Host::new(false);
        assert_eq!(host.show(5.0, &[GAME]), 0);
        assert_eq!(host.state.crop(), Crop { side: 0, found: 960 });
        assert_eq!(host.ask(SIZE.width), 0);
        assert_eq!(host.ask(960), 960);
        host.window = 2;
        assert_eq!(host.show(3.0, &[GAME]), 0);
    }

    #[test]
    fn scans_every_frame_only_while_something_can_be_hidden() {
        let mut host = Host::new(true);
        assert_eq!(host.state.pace(), ScanPace::Slow);
        host.show(5.0, &[GAME]);
        assert_eq!(host.state.pace(), ScanPace::EveryFrame);
        host.show(1.0, &[WHOLE]);
        assert_eq!(host.state.pace(), ScanPace::Slow);
        host.ask(960);
        assert_eq!(host.state.pace(), ScanPace::EveryFrame);
    }

    #[test]
    fn reports_each_change_once() {
        let (sender, crops) = std::sync::mpsc::channel();
        let sender = Mutex::new(sender);
        let on_change = Box::new(move |crop| sender.lock().unwrap().send(crop).unwrap());
        let watch = CropWatch::new(SIZE, CropRequest { is_automatic: false, side: None }, on_change);
        let ask = |side| watch.request(CropRequest { is_automatic: false, side });
        ask(Some(960));
        ask(Some(960));
        ask(None);
        assert_eq!(crops.try_iter().map(|crop| crop.side).collect::<Vec<_>>(), [960, 0]);
    }
}
