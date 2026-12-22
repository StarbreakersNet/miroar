//! Capture boxes plugged into the client: which ones the system sees, the modes each one announces,
//! and how a saved one is recognized when it comes back. Nothing here depends on a maker: a box is
//! any external video device the system lists, and its modes are only those it announces.

use std::fmt;
use std::sync::Arc;

use miroar_protocol::video::Resolution;
use serde::{Deserialize, Serialize};

/// Offered by default, in this order, when the box has them uncompressed: beyond, USB makes most
/// boxes compress the picture, which costs latency and detail.
const PREFERRED: [CaptureMode; 2] = [
    CaptureMode { resolution: Resolution { width: 2560, height: 1440 }, fps: 60, is_compressed: false },
    CaptureMode { resolution: Resolution { width: 1920, height: 1080 }, fps: 60, is_compressed: false },
];
/// Below this rate, a compressed but smooth mode is a better default.
const SMOOTH_FPS: u32 = 50;

/// A picture size and rate the user can choose.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureMode {
    pub resolution: Resolution,
    pub fps: u32,
    /// The box only sends this mode compressed (MJPEG, H.264…): the system decodes it.
    pub is_compressed: bool,
}

/// How a box sends its pixels: the four-character code the system gives.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct PixelCode(pub u32);

impl PixelCode {
    pub const NV12_VIDEO: Self = Self(u32::from_be_bytes(*b"420v"));
    pub const NV12_FULL: Self = Self(u32::from_be_bytes(*b"420f"));

    /// The smaller, the better for an SDR picture; `None`: compressed.
    fn rank(self) -> Option<u8> {
        match &self.0.to_be_bytes() {
            b"420v" | b"420f" => Some(0),
            b"yuvs" | b"2vuy" | b"yuvf" | b"422v" | b"422f" => Some(1),
            b"444v" | b"444f" | b"BGRA" | b"ARGB" | [0, 0, 0, 24 | 32] => Some(2),
            b"x420" | b"xf20" | b"x422" | b"xf22" | b"x444" | b"xf44" | b"v210" => Some(3),
            _ => None,
        }
    }

    pub fn is_compressed(self) -> bool {
        self.rank().is_none()
    }
}

impl fmt::Display for PixelCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let bytes = self.0.to_be_bytes();
        if bytes.iter().all(|byte| byte.is_ascii_graphic() || *byte == b' ') {
            write!(f, "{}", String::from_utf8_lossy(&bytes).trim_end())
        } else {
            write!(f, "{}", self.0)
        }
    }
}

impl fmt::Debug for PixelCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

/// One format of a box at one rate, as the system announces it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NativeFormat {
    pub pixels: PixelCode,
    pub resolution: Resolution,
    pub fps: f64,
}

impl NativeFormat {
    /// 59.94 and 60 are the same choice for the user.
    fn mode(&self) -> CaptureMode {
        CaptureMode {
            resolution: self.resolution,
            fps: self.fps.round() as u32,
            is_compressed: self.pixels.is_compressed(),
        }
    }
}

/// The rates offered for a format the box runs anywhere between `min` and `max` images per second.
pub fn rates(min: f64, max: f64) -> Vec<f64> {
    let usual = [60.0, 30.0].into_iter().filter(|&rate| min <= rate && rate < max - 0.5);
    std::iter::once(max).chain(usual).collect()
}

/// The modes to choose from, the largest and fastest first. A mode the box also has uncompressed is
/// only listed that way.
pub fn modes(formats: &[NativeFormat]) -> Vec<CaptureMode> {
    let mut modes: Vec<CaptureMode> =
        formats.iter().map(NativeFormat::mode).filter(|mode| mode.fps > 0 && mode.resolution.width > 0).collect();
    modes.sort_by_key(|mode| {
        let Resolution { width, height } = mode.resolution;
        (std::cmp::Reverse((u64::from(width) * u64::from(height), width, mode.fps)), mode.is_compressed)
    });
    modes.dedup_by_key(|mode| (mode.resolution, mode.fps));
    modes
}

/// The mode of a box whose user has chosen none.
pub fn default_mode(modes: &[CaptureMode]) -> Option<CaptureMode> {
    let is_offered = |mode: &&CaptureMode| modes.contains(mode);
    let is_full_hd = |mode: &CaptureMode| mode.resolution.width <= 1920 && mode.resolution.height <= 1080;
    let smooth = |mode: &&CaptureMode| mode.fps >= SMOOTH_FPS && mode.fps <= 60 && is_full_hd(mode);
    PREFERRED
        .iter()
        .find(is_offered)
        .or_else(|| modes.iter().filter(smooth).find(|mode| !mode.is_compressed))
        .or_else(|| modes.iter().find(smooth))
        .or_else(|| modes.iter().find(|mode| !mode.is_compressed))
        .or_else(|| modes.first())
        .copied()
}

/// Index of the format that gives `mode`: 8-bit pixels the renderer reads as they are first, then
/// the rate closest to the round one.
pub fn format_for(formats: &[NativeFormat], mode: &CaptureMode) -> Option<usize> {
    let distance = |format: &NativeFormat| (format.fps - f64::from(mode.fps)).abs();
    formats
        .iter()
        .enumerate()
        .filter(|(_, format)| format.mode() == *mode)
        .min_by(|(_, a), (_, b)| a.pixels.rank().cmp(&b.pixels.rank()).then(distance(a).total_cmp(&distance(b))))
        .map(|(index, _)| index)
}

/// A box plugged in now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureDevice {
    /// Given by the system. For a USB box, it may follow the port and change after a restart.
    pub id: String,
    pub name: String,
    /// The system's name for the model, the same for two identical boxes.
    pub model: String,
    pub modes: Vec<CaptureMode>,
}

/// What recognizes a saved box.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceKey {
    pub id: String,
    pub model: String,
}

impl CaptureDevice {
    pub fn key(&self) -> DeviceKey {
        DeviceKey { id: self.id.clone(), model: self.model.clone() }
    }
}

/// For each saved box, the one plugged in: the same id, else one of the same model that no other
/// saved box has.
pub fn match_devices<'a>(saved: &[DeviceKey], plugged: &'a [CaptureDevice]) -> Vec<Option<&'a CaptureDevice>> {
    let is_same = |key: &DeviceKey, device: &CaptureDevice| key.id == device.id && key.model == device.model;
    let mut free: Vec<&CaptureDevice> =
        plugged.iter().filter(|device| !saved.iter().any(|key| is_same(key, device))).collect();
    saved
        .iter()
        .map(|key| {
            plugged.iter().find(|device| is_same(key, device)).or_else(|| {
                let index = free.iter().position(|device| device.model == key.model)?;
                Some(free.remove(index))
            })
        })
        .collect()
}

/// A sound input of the client, among which the box's own is looked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SoundInput {
    pub name: String,
    pub model: String,
}

/// Index of the sound input that belongs to the video device: the same USB product, else the same
/// name. The system lists a box's picture and sound as two devices.
pub fn sound_of(name: &str, model: &str, inputs: &[SoundInput]) -> Option<usize> {
    let product = usb_product(model);
    inputs.iter().position(|input| product.is_some() && usb_product(&input.model) == product).or_else(|| {
        let name = normalized(name);
        inputs.iter().position(|input| {
            let input = normalized(&input.name);
            !name.is_empty() && !input.is_empty() && (input.starts_with(&name) || name.starts_with(&input))
        })
    })
}

/// Vendor and product, from "UVC Camera VendorID_4057 ProductID_155" (decimal) or "Name:0FD9:009B"
/// (hexadecimal), as macOS writes them for video and sound devices.
fn usb_product(model: &str) -> Option<(u32, u32)> {
    let decimal = |key: &str| {
        let digits = model.split_once(key)?.1;
        digits.split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()
    };
    if let (Some(vendor), Some(product)) = (decimal("VendorID_"), decimal("ProductID_")) {
        return Some((vendor, product));
    }
    let mut parts = model.rsplit(':');
    let mut hexadecimal =
        || parts.next().filter(|part| part.len() == 4).and_then(|part| u32::from_str_radix(part, 16).ok());
    let product = hexadecimal()?;
    Some((hexadecimal()?, product))
}

fn normalized(name: &str) -> String {
    name.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// The boxes plugged in, webcams included: the system does not tell them apart.
pub fn devices() -> Vec<CaptureDevice> {
    #[cfg(target_os = "macos")]
    return crate::macos::capture::devices();
    #[cfg(not(target_os = "macos"))]
    Vec::new()
}

pub fn is_supported() -> bool {
    cfg!(target_os = "macos")
}

/// Calls `on_change` each time a device is plugged in or out, until the app quits.
pub fn watch_devices(on_change: Arc<dyn Fn() + Send + Sync>) {
    #[cfg(target_os = "macos")]
    crate::macos::capture::watch_devices(on_change);
    #[cfg(not(target_os = "macos"))]
    drop(on_change);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn format(pixels: &[u8; 4], width: u32, height: u32, fps: f64) -> NativeFormat {
        NativeFormat { pixels: PixelCode(u32::from_be_bytes(*pixels)), resolution: Resolution { width, height }, fps }
    }

    fn mode(width: u32, height: u32, fps: u32, is_compressed: bool) -> CaptureMode {
        CaptureMode { resolution: Resolution { width, height }, fps, is_compressed }
    }

    fn device(id: &str, model: &str) -> CaptureDevice {
        CaptureDevice { id: id.into(), name: model.into(), model: model.into(), modes: Vec::new() }
    }

    #[test]
    fn modes_are_listed_once_the_largest_first_and_uncompressed_when_possible() {
        let formats = [
            format(b"dmb1", 1920, 1080, 60.0),
            format(b"420v", 1920, 1080, 59.94),
            format(b"420v", 1920, 1080, 60.0),
            format(b"x420", 1920, 1080, 60.0),
            format(b"dmb1", 3840, 2160, 60.0),
            format(b"420v", 3840, 2160, 30.0),
        ];
        assert_eq!(
            modes(&formats),
            [mode(3840, 2160, 60, true), mode(3840, 2160, 30, false), mode(1920, 1080, 60, false)]
        );
    }

    #[test]
    fn a_range_of_rates_offers_the_usual_ones() {
        assert_eq!(rates(1.0, 120.0), [120.0, 60.0, 30.0]);
        assert_eq!(rates(60.0, 60.0), [60.0]);
        assert_eq!(rates(59.94, 60.0), [60.0]);
    }

    #[test]
    fn a_mode_takes_the_plainest_pixels_and_the_roundest_rate() {
        let formats = [
            format(b"x420", 1920, 1080, 60.0),
            format(b"yuvs", 1920, 1080, 60.0),
            format(b"420v", 1920, 1080, 59.94),
            format(b"420v", 1920, 1080, 60.0),
        ];
        assert_eq!(format_for(&formats, &mode(1920, 1080, 60, false)), Some(3));
        assert_eq!(format_for(&formats[..2], &mode(1920, 1080, 60, false)), Some(1));
        assert_eq!(format_for(&formats, &mode(1920, 1080, 60, true)), None);
        assert_eq!(format_for(&formats, &mode(2560, 1440, 60, false)), None);
    }

    #[test]
    fn the_default_is_1440p60_then_1080p60_uncompressed() {
        let full = [mode(3840, 2160, 60, true), mode(2560, 1440, 60, false), mode(1920, 1080, 60, false)];
        assert_eq!(default_mode(&full), Some(full[1]));
        assert_eq!(default_mode(&full[2..]), Some(full[2]));
        assert_eq!(default_mode(&[]), None);
    }

    #[test]
    fn a_box_that_compresses_everything_smooth_still_gets_a_smooth_default() {
        let usb2 = [mode(1920, 1080, 60, true), mode(1920, 1080, 5, false), mode(1280, 720, 10, false)];
        assert_eq!(default_mode(&usb2), Some(usb2[0]));
        let slow = [mode(3840, 2160, 30, true), mode(1920, 1080, 30, false)];
        assert_eq!(default_mode(&slow), Some(slow[1]));
    }

    #[test]
    fn a_box_is_recognized_on_another_port_by_its_model() {
        let key = |id: &str, model: &str| DeviceKey { id: id.into(), model: model.into() };
        let plugged = [device("port-2", "box"), device("port-3", "webcam")];
        let ids = |saved: &[DeviceKey]| -> Vec<Option<String>> {
            match_devices(saved, &plugged).into_iter().map(|found| found.map(|device| device.id.clone())).collect()
        };
        assert_eq!(ids(&[key("port-1", "box")]), [Some("port-2".into())]);
        assert_eq!(ids(&[key("port-1", "box"), key("port-2", "box")]), [None, Some("port-2".into())]);
        assert_eq!(ids(&[key("port-3", "box"), key("port-1", "other")]), [Some("port-2".into()), None]);
    }

    #[test]
    fn the_sound_is_found_by_usb_product_then_by_name() {
        let input = |name: &str, model: &str| SoundInput { name: name.into(), model: model.into() };
        let inputs = [
            input("Mac mini Microphone", "Digital Mic"),
            input("USB Digital Audio", "USB Digital Audio:534D:2109"),
            input("Game Box Pro Audio", "Whatever"),
        ];
        assert_eq!(sound_of("USB Video", "UVC Camera VendorID_21325 ProductID_8457", &inputs), Some(1));
        assert_eq!(sound_of("Game Box Pro", "UVC Camera VendorID_1 ProductID_2", &inputs), Some(2));
        assert_eq!(sound_of("Other box", "Other", &inputs), None);
    }

    #[test]
    fn pixel_codes_read_as_letters() {
        assert_eq!(PixelCode::NV12_VIDEO.to_string(), "420v");
        assert_eq!(PixelCode(32).to_string(), "32");
        assert!(!PixelCode(32).is_compressed());
        assert!(PixelCode(u32::from_be_bytes(*b"jpeg")).is_compressed());
    }
}
