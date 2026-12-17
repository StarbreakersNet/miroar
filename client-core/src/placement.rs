//! Position et taille de la fenêtre du flux sur l'écran du client, en points, origine en bas à gauche
//! (repère d'AppKit). Sans dépendance au système : testé sous Linux, utilisé par `macos::window`.
//!
//! Cas d'usage principal : un flux 3840 × 1080 posé sans bordure sur la moitié basse d'un écran
//! 3840 × 2160, au pixel près.

use crate::platform::{WindowMode, WindowPlacement};

/// Part de l'écran occupée au plus par une fenêtre centrée.
const CENTERED_SHARE: f64 = 0.9;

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

/// L'écran tel qu'AppKit le décrit (`NSScreen`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Screen {
    pub frame: Rect,
    /// Sans la barre des menus ni le Dock.
    pub visible: Rect,
    /// Pixels par point (2 sur un écran Retina).
    pub scale: f64,
}

/// Rectangle du contenu (le flux, sans la barre de titre) pour une vidéo de `video_width` ×
/// `video_height` pixels. `title_bar` est la hauteur de la barre de titre en mode fenêtré.
pub fn content_rect(
    screen: &Screen,
    video_width: u32,
    video_height: u32,
    mode: WindowMode,
    placement: WindowPlacement,
    title_bar: f64,
) -> Rect {
    let region = region(screen, mode, placement);
    let chrome = if mode == WindowMode::Windowed { title_bar } else { 0.0 };
    let available = Rect { height: (region.height - chrome).max(1.0), ..region };
    let aspect = f64::from(video_width.max(1)) / f64::from(video_height.max(1));
    let (width, height) = match placement {
        WindowPlacement::Center | WindowPlacement::Remembered => {
            let natural = (f64::from(video_width) / screen.scale, f64::from(video_height) / screen.scale);
            let limit = (available.width * CENTERED_SHARE, available.height * CENTERED_SHARE);
            fit(aspect, natural.0.min(limit.0), natural.1.min(limit.1))
        }
        WindowPlacement::TopHalf | WindowPlacement::BottomHalf => fit(aspect, available.width, available.height),
    };
    let x = available.x + (available.width - width) / 2.0;
    let y = match placement {
        WindowPlacement::Center | WindowPlacement::Remembered => available.y + (available.height - height) / 2.0,
        WindowPlacement::TopHalf => available.top() - height,
        WindowPlacement::BottomHalf => available.y,
    };
    Rect::new(x.round(), y.round(), width.round(), height.round())
}

/// Sans bordure, les moitiés se calculent sur l'écran entier (au pixel près), sans passer sous la
/// barre des menus ; fenêtrée, sur la partie visible.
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

/// Le plus grand rectangle aux proportions `aspect` qui tient dans `width` × `height`.
fn fit(aspect: f64, width: f64, height: f64) -> (f64, f64) {
    if width / height > aspect { (height * aspect, height) } else { (width, width / aspect) }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Odyssey Ark 2 en 4K, « 1920 × 1080 » HiDPI : barre des menus de 25 points, Dock masqué.
    fn ark() -> Screen {
        Screen { frame: Rect::new(0.0, 0.0, 1920.0, 1080.0), visible: Rect::new(0.0, 0.0, 1920.0, 1055.0), scale: 2.0 }
    }

    #[test]
    fn borderless_ultrawide_fills_the_bottom_half_pixel_for_pixel() {
        let rect = content_rect(&ark(), 3840, 1080, WindowMode::Borderless, WindowPlacement::BottomHalf, 28.0);
        assert_eq!(rect, Rect::new(0.0, 0.0, 1920.0, 540.0));
    }

    #[test]
    fn borderless_top_half_stays_below_the_menu_bar() {
        let rect = content_rect(&ark(), 3840, 1080, WindowMode::Borderless, WindowPlacement::TopHalf, 28.0);
        assert_eq!(rect.y + rect.height, 1055.0);
        assert!(rect.y >= 540.0);
        assert!((rect.width / rect.height - 32.0 / 9.0).abs() < 0.01);
    }

    #[test]
    fn windowed_bottom_half_leaves_room_for_the_title_bar() {
        let rect = content_rect(&ark(), 3840, 1080, WindowMode::Windowed, WindowPlacement::BottomHalf, 28.0);
        assert_eq!(rect.y, 0.0);
        assert!(rect.y + rect.height + 28.0 <= 527.5 + 0.5);
        assert!((rect.width / rect.height - 32.0 / 9.0).abs() < 0.01);
    }

    #[test]
    fn centered_window_keeps_its_natural_size_when_it_fits() {
        let rect = content_rect(&ark(), 1920, 1080, WindowMode::Windowed, WindowPlacement::Center, 28.0);
        assert_eq!((rect.width, rect.height), (960.0, 540.0));
        assert_eq!(rect.x, 480.0);
    }

    #[test]
    fn centered_window_shrinks_to_the_screen() {
        let rect = content_rect(&ark(), 7680, 2160, WindowMode::Windowed, WindowPlacement::Center, 28.0);
        assert_eq!(rect.width, 1728.0);
        assert_eq!(rect.height, 486.0);
    }
}
