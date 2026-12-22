//! Hiding the black bars a game leaves on the left and right of the host's picture.
//!
//! The host finds the bars before compression, where black is exact, and decides when they are
//! hidden; the client only shows it. Sizes are in stream pixels, the same on both sides.

use serde::{Deserialize, Serialize};

use crate::video::Resolution;

/// What the client wants hidden; each request replaces the previous one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CropRequest {
    /// The bars hide by themselves when a game leaves some.
    pub is_automatic: bool,
    /// Chosen by hand until another game comes to the front: the width hidden on each side, 0 for
    /// the whole picture.
    #[serde(default)]
    pub side: Option<u32>,
}

/// What the client shows now.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Crop {
    /// Width hidden on each side, 0 for the whole picture.
    pub side: u32,
    /// Width of the last bars found during this stream, 0 if none.
    pub found: u32,
}

/// The bars of a centered 16:9 picture, 0 when `size` is not wider than that.
pub fn widescreen_side(size: Resolution) -> u32 {
    size.width.saturating_sub(size.height * 16 / 9) / 2
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn widescreen_bars_only_exist_on_a_wider_picture() {
        assert_eq!(widescreen_side(Resolution::DUAL_FHD), 960);
        assert_eq!(widescreen_side(Resolution { width: 3440, height: 1440 }), 440);
        assert_eq!(widescreen_side(Resolution::UHD), 0);
        assert_eq!(widescreen_side(Resolution { width: 1600, height: 1200 }), 0);
    }
}
