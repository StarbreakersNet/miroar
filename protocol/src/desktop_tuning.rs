//! How the host cuts its windows out of the picture while the client hides its desktop, adjusted by eye on
//! the client while the stream plays.

use serde::{Deserialize, Serialize};

/// A client may leave some values out: the default ones are used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DesktopTuning {
    /// Screen pixels taken off the edges of a window, on top of the border Windows draws; negative to give
    /// some back.
    pub edge_trim: i8,
    /// In pixels at 100 %.
    pub corner_radius: u8,
    /// The same for what the system draws in a larger window: Start, quick settings, menus, tooltips.
    pub panel_trim: i8,
    pub panel_radius: u8,
    /// A moving window is cut down to what it covered this long before and after its image was composed.
    pub motion_margin_us: u16,
    /// Added to the time Windows is found to take between placing the windows and showing the image.
    pub motion_shift_us: i16,
}

impl Default for DesktopTuning {
    fn default() -> Self {
        Self {
            edge_trim: 1,
            corner_radius: 8,
            panel_trim: 1,
            panel_radius: 8,
            motion_margin_us: 1500,
            motion_shift_us: 0,
        }
    }
}

impl DesktopTuning {
    /// Whatever a client asks for, the windows stay recognizable.
    pub fn within_bounds(self) -> Self {
        Self {
            edge_trim: self.edge_trim.clamp(-4, 16),
            corner_radius: self.corner_radius.min(32),
            panel_trim: self.panel_trim.clamp(-32, 32),
            panel_radius: self.panel_radius.min(32),
            motion_margin_us: self.motion_margin_us.min(10_000),
            motion_shift_us: self.motion_shift_us.clamp(-10_000, 10_000),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_left_out_or_out_of_bounds_are_harmless() {
        let some = serde_json::from_str::<DesktopTuning>(r#"{"edgeTrim":2,"someday":1}"#).unwrap();
        assert_eq!(some, DesktopTuning { edge_trim: 2, ..DesktopTuning::default() });
        assert_eq!(some.within_bounds(), some);
        let wild = DesktopTuning { edge_trim: i8::MAX, motion_shift_us: i16::MIN, ..some }.within_bounds();
        assert_eq!((wild.edge_trim, wild.motion_shift_us), (16, -10_000));
    }
}
