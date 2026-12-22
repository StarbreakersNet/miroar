//! Position and size of the stream window on the client's display, and of the picture in the window,
//! in points, origin at the bottom left (AppKit coordinates). No system dependency: tested on Linux,
//! used by `macos::window`.
//!
//! Main use case: a 3840 × 1080 stream placed borderless on the bottom half of a
//! 3840 × 2160 display, pixel-exact.

use crate::actions::Point;
use crate::platform::{Scaling, WindowMode, WindowPlacement};

/// Largest share of the display taken by a centered window.
const CENTERED_SHARE: f64 = 0.9;
/// Around the stream window's menu, where the pointer shows it.
const MENU_ZONE_MARGIN_X: f64 = 40.0;
const MENU_ZONE_MARGIN_Y: f64 = 12.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    pub const fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self { x, y, width, height }
    }

    fn top(self) -> f64 {
        self.y + self.height
    }

    /// Edges included.
    fn contains(self, x: f64, y: f64) -> bool {
        (self.x..=self.x + self.width).contains(&x) && (self.y..=self.top()).contains(&y)
    }

    fn lower_half(self) -> Self {
        Self { height: self.height / 2.0, ..self }
    }

    fn upper_half(self) -> Self {
        Self { y: self.y + self.height / 2.0, height: self.height / 2.0, ..self }
    }

    fn below(self, top: f64) -> Self {
        Self { height: self.height.min(top - self.y).max(0.0), ..self }
    }
}

/// The display as AppKit describes it (`NSScreen`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Screen {
    pub frame: Rect,
    /// Without the menu bar or the Dock.
    pub visible: Rect,
    /// Pixels per point (2 on a Retina display).
    pub scale: f64,
}

/// Content rectangle (the stream, without the title bar) for a video of `video_width` ×
/// `video_height` pixels. `title_bar` is the title bar height in windowed mode.
///
/// Fit keeps the stream's proportions; on a half, fill and stretch take the whole half;
/// native and integer scaling size the window to whole stream pixels.
pub fn content_rect(
    screen: &Screen,
    video_width: u32,
    video_height: u32,
    mode: WindowMode,
    placement: WindowPlacement,
    scaling: Scaling,
    title_bar: f64,
) -> Rect {
    let region = region(screen, mode, placement);
    let chrome = if mode == WindowMode::Windowed { title_bar } else { 0.0 };
    let available = Rect { height: (region.height - chrome).max(1.0), ..region };
    let video = Video::new(video_width, video_height, screen.scale);
    let is_half = matches!(placement, WindowPlacement::TopHalf | WindowPlacement::BottomHalf);
    let (width, height) = match scaling {
        Scaling::Native | Scaling::Integer => {
            let factor = if scaling == Scaling::Native { 1.0 } else { video.integer_factor(available).max(1.0) };
            (video.natural.0 * factor, video.natural.1 * factor)
        }
        Scaling::Fill | Scaling::Stretch if is_half => (available.width, available.height),
        Scaling::Fit | Scaling::Fill | Scaling::Stretch if is_half => {
            fit(video.aspect, available.width, available.height)
        }
        Scaling::Fit | Scaling::Fill | Scaling::Stretch => {
            let limit = (available.width * CENTERED_SHARE, available.height * CENTERED_SHARE);
            fit(video.aspect, video.natural.0.min(limit.0), video.natural.1.min(limit.1))
        }
    };
    let (width, height) = (width.min(available.width), height.min(available.height));
    let x = available.x + (available.width - width) / 2.0;
    let y = match placement {
        WindowPlacement::Center | WindowPlacement::Remembered => available.y + (available.height - height) / 2.0,
        WindowPlacement::TopHalf => available.top() - height,
        WindowPlacement::BottomHalf => available.y,
    };
    Rect::new(x.round(), y.round(), width.round(), height.round())
}

/// The picture inside a window content of `view_width` × `view_height` points, centered. It can
/// overflow the window (fill, native): the window cuts it. Integer scaling that does not fit even
/// once falls back to fit.
pub fn image_rect(
    view_width: f64,
    view_height: f64,
    scale: f64,
    video_width: u32,
    video_height: u32,
    scaling: Scaling,
) -> Rect {
    let video = Video::new(video_width, video_height, scale);
    let view = Rect::new(0.0, 0.0, view_width.max(1.0), view_height.max(1.0));
    let (width, height) = match scaling {
        Scaling::Fit => fit(video.aspect, view.width, view.height),
        Scaling::Fill => cover(video.aspect, view.width, view.height),
        Scaling::Stretch => (view.width, view.height),
        Scaling::Native => video.natural,
        Scaling::Integer => match video.integer_factor(view) {
            factor if factor >= 1.0 => (video.natural.0 * factor, video.natural.1 * factor),
            _ => fit(video.aspect, view.width, view.height),
        },
    };
    let snap = |value: f64| (value * scale).round() / scale;
    Rect::new(snap((view.width - width) / 2.0), snap((view.height - height) / 2.0), snap(width), snap(height))
}

/// Where a point of the content (origin at the bottom left) falls on the picture placed at `image`:
/// from 0 to 1, from the picture's top left corner. A point beside the picture (black bars) is brought
/// back to its nearest edge.
pub fn point_in_image(image: Rect, x: f64, y: f64) -> Point {
    let fraction = |value: f64, start: f64, length: f64| ((value - start) / length.max(f64::EPSILON)).clamp(0.0, 1.0);
    Point { x: fraction(x, image.x, image.width), y: 1.0 - fraction(y, image.y, image.height) }
}

/// The reverse of [`point_in_image`]: where `point` of the picture placed at `image` falls in a
/// `view_width` × `view_height` content, origin at the bottom left. `None` where the window cuts the picture.
pub fn point_in_view(image: Rect, view_width: f64, view_height: f64, point: Point) -> Option<(f64, f64)> {
    let (x, y) = (image.x + point.x * image.width, image.y + (1.0 - point.y) * image.height);
    Rect::new(0.0, 0.0, view_width, view_height).contains(x, y).then_some((x, y))
}

/// Where a point of the desktop (origin at the bottom left) falls on the display at `screen`: from 0
/// to 1, from its top left corner. `None` for a point of another display.
pub fn point_on_screen(screen: Rect, x: f64, y: f64) -> Option<Point> {
    screen.contains(x, y).then(|| point_in_image(screen, x, y))
}

/// Where the pointer shows the stream window's menu, centered at the top of a `view_width` × `view_height`
/// content: the menu of `menu_width` × `menu_height` with a margin, never wider or taller than the content.
pub fn menu_zone(view_width: f64, view_height: f64, menu_width: f64, menu_height: f64) -> Rect {
    let width = (menu_width + 2.0 * MENU_ZONE_MARGIN_X).min(view_width);
    let height = (menu_height + MENU_ZONE_MARGIN_Y).min(view_height);
    Rect::new(((view_width - width) / 2.0).round(), view_height - height, width.round(), height)
}

/// A window of `width` × `height` whose top left corner stays where `saved` had it, moved back
/// onto the display if it overflows. For integer and 1:1 scaling, whose size follows the stream's
/// pixels: only the position is remembered.
pub fn anchored_frame(saved: Rect, width: f64, height: f64, screen: &Screen) -> Rect {
    let bounds = screen.frame.below(screen.visible.top());
    let x = saved.x.min(bounds.x + bounds.width - width).max(bounds.x);
    let y = (saved.top() - height).min(bounds.top() - height).max(bounds.y);
    Rect::new(x.round(), y.round(), width, height)
}

struct Video {
    aspect: f64,
    /// One stream pixel per screen pixel, in points.
    natural: (f64, f64),
}

impl Video {
    fn new(width: u32, height: u32, scale: f64) -> Self {
        let (width, height) = (f64::from(width.max(1)), f64::from(height.max(1)));
        Self { aspect: width / height, natural: (width / scale, height / scale) }
    }

    /// How many whole times the stream fits in `area`; 0 if not even once.
    fn integer_factor(&self, area: Rect) -> f64 {
        (area.width / self.natural.0).min(area.height / self.natural.1).floor()
    }
}

/// Borderless, halves are computed on the whole display (pixel-exact), without going under the
/// menu bar; windowed, on the visible area.
fn region(screen: &Screen, mode: WindowMode, placement: WindowPlacement) -> Rect {
    let base = match mode {
        WindowMode::Borderless => screen.frame,
        WindowMode::Windowed | WindowMode::Fullscreen => screen.visible,
    };
    let region = match placement {
        WindowPlacement::Center | WindowPlacement::Remembered => base,
        WindowPlacement::TopHalf => base.upper_half(),
        WindowPlacement::BottomHalf => base.lower_half(),
    };
    region.below(screen.visible.top())
}

/// The largest rectangle with the `aspect` ratio that fits in `width` × `height`.
fn fit(aspect: f64, width: f64, height: f64) -> (f64, f64) {
    if width / height > aspect { (height * aspect, height) } else { (width, width / aspect) }
}

/// The smallest rectangle with the `aspect` ratio that covers `width` × `height`.
fn cover(aspect: f64, width: f64, height: f64) -> (f64, f64) {
    if width / height > aspect { (width, width / aspect) } else { (height * aspect, height) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_click_maps_to_the_host_picture_from_its_top_left() {
        let image = Rect::new(100.0, 0.0, 800.0, 400.0);
        assert_eq!(point_in_image(image, 500.0, 300.0), Point { x: 0.5, y: 0.25 });
        assert_eq!(point_in_image(image, 20.0, 0.0), Point { x: 0.0, y: 1.0 });
        assert_eq!(point_in_image(image, 990.0, 500.0), Point { x: 1.0, y: 0.0 });
    }

    #[test]
    fn a_point_of_the_picture_goes_back_where_it_was_clicked() {
        for scaling in [Scaling::Fit, Scaling::Fill, Scaling::Stretch, Scaling::Integer, Scaling::Native] {
            let image = image_rect(1500.0, 700.0, 2.0, 3840, 1080, scaling);
            let (x, y) = (image.x.max(0.0) + 90.0, image.y.max(0.0) + 60.0);
            let back = point_in_view(image, 1500.0, 700.0, point_in_image(image, x, y)).expect("a visible point");
            assert!((back.0 - x).abs() < 1e-6 && (back.1 - y).abs() < 1e-6, "{scaling:?}: {back:?}");
        }
    }

    #[test]
    fn a_point_the_window_cuts_has_no_place() {
        let image = image_rect(1920.0, 1080.0, 2.0, 3840, 1080, Scaling::Fill);
        assert_eq!(point_in_view(image, 1920.0, 1080.0, Point { x: 0.1, y: 0.5 }), None);
        assert_eq!(point_in_view(image, 1920.0, 1080.0, Point { x: 0.5, y: 0.5 }), Some((960.0, 540.0)));
        assert_eq!(point_in_view(image, 1920.0, 1080.0, Point { x: 0.5, y: 0.0 }), Some((960.0, 1080.0)));
    }

    #[test]
    fn a_point_of_the_desktop_belongs_to_one_display() {
        let left = Rect::new(-2560.0, -200.0, 2560.0, 1440.0);
        assert_eq!(point_on_screen(left, -1920.0, 880.0), Some(Point { x: 0.25, y: 0.25 }));
        assert_eq!(point_on_screen(ark().frame, -1920.0, 880.0), None);
    }

    #[test]
    fn menu_zone_is_the_menu_and_a_margin_at_the_top_center() {
        assert_eq!(menu_zone(1920.0, 540.0, 760.0, 44.0), Rect::new(540.0, 484.0, 840.0, 56.0));
        assert_eq!(menu_zone(600.0, 40.0, 760.0, 44.0), Rect::new(0.0, 0.0, 600.0, 40.0));
    }

    /// Odyssey Ark 2 in 4K, "1920 × 1080" HiDPI: 25-point menu bar, Dock hidden.
    fn ark() -> Screen {
        Screen { frame: Rect::new(0.0, 0.0, 1920.0, 1080.0), visible: Rect::new(0.0, 0.0, 1920.0, 1055.0), scale: 2.0 }
    }

    #[test]
    fn borderless_ultrawide_fills_the_bottom_half_pixel_for_pixel() {
        let rect =
            content_rect(&ark(), 3840, 1080, WindowMode::Borderless, WindowPlacement::BottomHalf, Scaling::Fit, 28.0);
        assert_eq!(rect, Rect::new(0.0, 0.0, 1920.0, 540.0));
    }

    #[test]
    fn borderless_top_half_stays_below_the_menu_bar() {
        let rect =
            content_rect(&ark(), 3840, 1080, WindowMode::Borderless, WindowPlacement::TopHalf, Scaling::Fit, 28.0);
        assert_eq!(rect.y + rect.height, 1055.0);
        assert!(rect.y >= 540.0);
        assert!((rect.width / rect.height - 32.0 / 9.0).abs() < 0.01);
    }

    #[test]
    fn windowed_bottom_half_leaves_room_for_the_title_bar() {
        let rect =
            content_rect(&ark(), 3840, 1080, WindowMode::Windowed, WindowPlacement::BottomHalf, Scaling::Fit, 28.0);
        assert_eq!(rect.y, 0.0);
        assert!(rect.y + rect.height + 28.0 <= 527.5 + 0.5);
        assert!((rect.width / rect.height - 32.0 / 9.0).abs() < 0.01);
    }

    #[test]
    fn centered_window_keeps_its_natural_size_when_it_fits() {
        let rect = content_rect(&ark(), 1920, 1080, WindowMode::Windowed, WindowPlacement::Center, Scaling::Fit, 28.0);
        assert_eq!((rect.width, rect.height), (960.0, 540.0));
        assert_eq!(rect.x, 480.0);
    }

    #[test]
    fn fill_and_stretch_take_the_whole_half() {
        for scaling in [Scaling::Fill, Scaling::Stretch] {
            let rect =
                content_rect(&ark(), 1920, 1080, WindowMode::Borderless, WindowPlacement::BottomHalf, scaling, 28.0);
            assert_eq!(rect, Rect::new(0.0, 0.0, 1920.0, 540.0));
        }
        let fit =
            content_rect(&ark(), 1920, 1080, WindowMode::Borderless, WindowPlacement::BottomHalf, Scaling::Fit, 28.0);
        assert_eq!(fit, Rect::new(480.0, 0.0, 960.0, 540.0));
    }

    #[test]
    fn integer_scaling_sizes_the_window_to_whole_pixels() {
        let rect =
            content_rect(&ark(), 1280, 720, WindowMode::Borderless, WindowPlacement::Center, Scaling::Integer, 28.0);
        assert_eq!((rect.width, rect.height), (1280.0, 720.0));
        let native =
            content_rect(&ark(), 1280, 720, WindowMode::Borderless, WindowPlacement::Center, Scaling::Native, 28.0);
        assert_eq!((native.width, native.height), (640.0, 360.0));
    }

    #[test]
    fn picture_in_a_fullscreen_window() {
        let fit = image_rect(1920.0, 1080.0, 2.0, 3840, 1080, Scaling::Fit);
        assert_eq!(fit, Rect::new(0.0, 270.0, 1920.0, 540.0));
        let fill = image_rect(1920.0, 1080.0, 2.0, 3840, 1080, Scaling::Fill);
        assert_eq!(fill, Rect::new(-960.0, 0.0, 3840.0, 1080.0));
        let stretch = image_rect(1920.0, 1080.0, 2.0, 3840, 1080, Scaling::Stretch);
        assert_eq!(stretch, Rect::new(0.0, 0.0, 1920.0, 1080.0));
        let native = image_rect(1920.0, 1080.0, 2.0, 1920, 1080, Scaling::Native);
        assert_eq!(native, Rect::new(480.0, 270.0, 960.0, 540.0));
    }

    #[test]
    fn integer_scaling_doubles_1080p_on_a_4k_display() {
        let rect = image_rect(1920.0, 1080.0, 2.0, 1920, 1080, Scaling::Integer);
        assert_eq!(rect, Rect::new(0.0, 0.0, 1920.0, 1080.0));
        let odd = image_rect(1920.0, 1080.0, 2.0, 1280, 1024, Scaling::Integer);
        assert_eq!((odd.width, odd.height), (1280.0, 1024.0));
        let too_large = image_rect(960.0, 540.0, 2.0, 3840, 2160, Scaling::Integer);
        assert_eq!(too_large, Rect::new(0.0, 0.0, 960.0, 540.0));
    }

    #[test]
    fn remembered_position_keeps_the_top_left_corner() {
        let saved = Rect::new(100.0, 300.0, 800.0, 400.0);
        let rect = anchored_frame(saved, 1920.0, 540.0, &ark());
        assert_eq!(rect, Rect::new(0.0, 160.0, 1920.0, 540.0));
        let low = anchored_frame(Rect::new(200.0, 0.0, 960.0, 100.0), 960.0, 540.0, &ark());
        assert_eq!(low, Rect::new(200.0, 0.0, 960.0, 540.0));
        let high = anchored_frame(Rect::new(0.0, 900.0, 960.0, 540.0), 960.0, 540.0, &ark());
        assert_eq!(high.y + high.height, 1055.0);
    }

    #[test]
    fn centered_window_shrinks_to_the_screen() {
        let rect = content_rect(&ark(), 7680, 2160, WindowMode::Windowed, WindowPlacement::Center, Scaling::Fit, 28.0);
        assert_eq!(rect.width, 1728.0);
        assert_eq!(rect.height, 486.0);
    }
}
