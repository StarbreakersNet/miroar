//! Color state of the captured display (HDR on or off in Windows, SDR white level), and the
//! DisplayConfig queries shared with the display list.

use std::mem;

use miroar_protocol::video::SourceColor;
use windows::Win32::Devices::Display::{
    DISPLAYCONFIG_DEVICE_INFO_GET_SDR_WHITE_LEVEL, DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
    DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME, DISPLAYCONFIG_DEVICE_INFO_HEADER, DISPLAYCONFIG_DEVICE_INFO_TYPE,
    DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_PATH_INFO, DISPLAYCONFIG_SDR_WHITE_LEVEL, DISPLAYCONFIG_SOURCE_DEVICE_NAME,
    DISPLAYCONFIG_TARGET_DEVICE_NAME, DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes, QDC_ONLY_ACTIVE_PATHS,
    QueryDisplayConfig,
};
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::Graphics::Dxgi::Common::DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020;
use windows::Win32::Graphics::Dxgi::{IDXGIOutput1, IDXGIOutput6};
use windows::core::Interface;

/// Windows' default SDR white in HDR, and the reference white of the BT.2408 recommendation.
pub const DEFAULT_SDR_WHITE_NITS: f32 = 203.0;
/// scRGB: 1.0 is 80 nits.
pub const SCRGB_WHITE_NITS: f32 = 80.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DisplayColor {
    pub is_hdr: bool,
    /// Luminance given to the white of SDR apps (Windows "SDR content brightness" setting).
    pub sdr_white_nits: f32,
}

impl DisplayColor {
    const UNKNOWN: Self = Self { is_hdr: false, sdr_white_nits: DEFAULT_SDR_WHITE_NITS };

    pub fn to_source(self, is_hdr_capture: bool) -> SourceColor {
        SourceColor {
            is_hdr_display: self.is_hdr,
            is_hdr_capture,
            sdr_white_nits: self.sdr_white_nits.round().clamp(0.0, f32::from(u16::MAX)) as u16,
        }
    }
}

pub fn query(output: &IDXGIOutput1) -> DisplayColor {
    let Ok(output) = output.cast::<IDXGIOutput6>() else {
        return DisplayColor::UNKNOWN;
    };
    // SAFETY: valid DXGI output.
    let Ok(desc) = (unsafe { output.GetDesc1() }) else {
        return DisplayColor::UNKNOWN;
    };
    let is_hdr = desc.ColorSpace == DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020;
    let sdr_white_nits = sdr_white_level(&desc.DeviceName).unwrap_or_else(|| {
        if is_hdr {
            log::warn!("Cannot read display SDR white level, assuming {DEFAULT_SDR_WHITE_NITS} nits");
        }
        DEFAULT_SDR_WHITE_NITS
    });
    DisplayColor { is_hdr, sdr_white_nits }
}

/// Finds the display by its GDI name (`\\.\DISPLAY1`) among Windows' active paths.
fn sdr_white_level(device_name: &[u16; 32]) -> Option<f32> {
    let paths = active_paths()?;
    let path = paths.iter().find(|path| source_name(path).is_some_and(|name| &name == device_name))?;
    let mut white = DISPLAYCONFIG_SDR_WHITE_LEVEL {
        header: header(DISPLAYCONFIG_DEVICE_INFO_GET_SDR_WHITE_LEVEL, mem::size_of::<DISPLAYCONFIG_SDR_WHITE_LEVEL>()),
        SDRWhiteLevel: 0,
    };
    white.header.adapterId = path.targetInfo.adapterId;
    white.header.id = path.targetInfo.id;
    // SAFETY: the header announces the type and size of the structure containing it.
    if unsafe { DisplayConfigGetDeviceInfo(&mut white.header) } != 0 || white.SDRWhiteLevel == 0 {
        return None;
    }
    // Windows gives a multiple of 80 nits, multiplied by 1000.
    Some(white.SDRWhiteLevel as f32 / 1000.0 * SCRGB_WHITE_NITS)
}

/// Windows' active display paths: one per display showing the desktop.
pub(super) fn active_paths() -> Option<Vec<DISPLAYCONFIG_PATH_INFO>> {
    let (mut path_count, mut mode_count) = (0, 0);
    // SAFETY: two counters valid during the call.
    if unsafe { GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut path_count, &mut mode_count) } != ERROR_SUCCESS
    {
        return None;
    }
    let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); path_count as usize];
    let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); mode_count as usize];
    // SAFETY: the arrays have the size announced by the counters, which receive the number actually written.
    let status = unsafe {
        QueryDisplayConfig(
            QDC_ONLY_ACTIVE_PATHS,
            &mut path_count,
            paths.as_mut_ptr(),
            &mut mode_count,
            modes.as_mut_ptr(),
            None,
        )
    };
    if status != ERROR_SUCCESS {
        return None;
    }
    paths.truncate(path_count as usize);
    Some(paths)
}

/// The monitor connected to a path: its name and its device path, which stays the same across restarts.
pub(super) fn target_name(path: &DISPLAYCONFIG_PATH_INFO) -> Option<DISPLAYCONFIG_TARGET_DEVICE_NAME> {
    let mut target = DISPLAYCONFIG_TARGET_DEVICE_NAME {
        header: header(DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME, mem::size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>()),
        ..Default::default()
    };
    target.header.adapterId = path.targetInfo.adapterId;
    target.header.id = path.targetInfo.id;
    // SAFETY: the header announces the type and size of the structure containing it.
    (unsafe { DisplayConfigGetDeviceInfo(&mut target.header) } == 0).then_some(target)
}

pub(super) fn source_name(path: &DISPLAYCONFIG_PATH_INFO) -> Option<[u16; 32]> {
    let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
        header: header(DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, mem::size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>()),
        ..Default::default()
    };
    source.header.adapterId = path.sourceInfo.adapterId;
    source.header.id = path.sourceInfo.id;
    // SAFETY: the header announces the type and size of the structure containing it.
    (unsafe { DisplayConfigGetDeviceInfo(&mut source.header) } == 0).then_some(source.viewGdiDeviceName)
}

fn header(kind: DISPLAYCONFIG_DEVICE_INFO_TYPE, size: usize) -> DISPLAYCONFIG_DEVICE_INFO_HEADER {
    DISPLAYCONFIG_DEVICE_INFO_HEADER { r#type: kind, size: size as u32, ..Default::default() }
}
