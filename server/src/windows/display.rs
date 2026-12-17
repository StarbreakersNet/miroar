//! État couleur de l'écran capturé : HDR activé ou non dans Windows, et niveau du blanc SDR.

use std::mem;

use miroar_protocol::video::SourceColor;
use windows::Win32::Devices::Display::{
    DISPLAYCONFIG_DEVICE_INFO_GET_SDR_WHITE_LEVEL, DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
    DISPLAYCONFIG_DEVICE_INFO_HEADER, DISPLAYCONFIG_DEVICE_INFO_TYPE, DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_PATH_INFO,
    DISPLAYCONFIG_SDR_WHITE_LEVEL, DISPLAYCONFIG_SOURCE_DEVICE_NAME, DisplayConfigGetDeviceInfo,
    GetDisplayConfigBufferSizes, QDC_ONLY_ACTIVE_PATHS, QueryDisplayConfig,
};
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::Graphics::Dxgi::Common::DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020;
use windows::Win32::Graphics::Dxgi::{IDXGIOutput1, IDXGIOutput6};
use windows::core::Interface;

/// Blanc SDR par défaut de Windows en HDR, et blanc de référence de la recommandation BT.2408.
pub const DEFAULT_SDR_WHITE_NITS: f32 = 203.0;
/// scRGB : 1.0 vaut 80 nits.
pub const SCRGB_WHITE_NITS: f32 = 80.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DisplayColor {
    pub is_hdr: bool,
    /// Luminance donnée au blanc des applications SDR (réglage "Luminosité du contenu SDR").
    pub sdr_white_nits: f32,
    /// Luminances annoncées par l'écran (ou par l'étalonnage HDR de Windows) ; 0 si inconnues.
    pub max_luminance_nits: f32,
    pub max_full_frame_nits: f32,
    pub min_luminance_nits: f32,
}

impl DisplayColor {
    const UNKNOWN: Self = Self {
        is_hdr: false,
        sdr_white_nits: DEFAULT_SDR_WHITE_NITS,
        max_luminance_nits: 0.0,
        max_full_frame_nits: 0.0,
        min_luminance_nits: 0.0,
    };

    pub fn to_source(self, is_hdr_capture: bool) -> SourceColor {
        let nits = |value: f32| value.round().clamp(0.0, f32::from(u16::MAX)) as u16;
        SourceColor {
            is_hdr_display: self.is_hdr,
            is_hdr_capture,
            sdr_white_nits: nits(self.sdr_white_nits),
            max_luminance_nits: nits(self.max_luminance_nits),
            max_full_frame_nits: nits(self.max_full_frame_nits),
            min_luminance_millinits: (self.min_luminance_nits * 1000.0).round().max(0.0) as u32,
        }
    }
}

pub fn query(output: &IDXGIOutput1) -> DisplayColor {
    let Ok(output) = output.cast::<IDXGIOutput6>() else {
        return DisplayColor::UNKNOWN;
    };
    // SAFETY: sortie DXGI valide.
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
    DisplayColor {
        is_hdr,
        sdr_white_nits,
        max_luminance_nits: desc.MaxLuminance,
        max_full_frame_nits: desc.MaxFullFrameLuminance,
        min_luminance_nits: desc.MinLuminance,
    }
}

/// Retrouve l'écran par son nom GDI (`\\.\DISPLAY1`) parmi les chemins actifs de Windows.
fn sdr_white_level(device_name: &[u16; 32]) -> Option<f32> {
    let (mut path_count, mut mode_count) = (0, 0);
    // SAFETY: deux compteurs valides pendant l'appel.
    if unsafe { GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut path_count, &mut mode_count) } != ERROR_SUCCESS
    {
        return None;
    }
    let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); path_count as usize];
    let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); mode_count as usize];
    // SAFETY: les tableaux ont la taille annoncée par les compteurs, qui reçoivent le nombre réellement écrit.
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
    let path = paths.iter().find(|path| source_name(path).is_some_and(|name| &name == device_name))?;
    let mut white = DISPLAYCONFIG_SDR_WHITE_LEVEL {
        header: header(DISPLAYCONFIG_DEVICE_INFO_GET_SDR_WHITE_LEVEL, mem::size_of::<DISPLAYCONFIG_SDR_WHITE_LEVEL>()),
        SDRWhiteLevel: 0,
    };
    white.header.adapterId = path.targetInfo.adapterId;
    white.header.id = path.targetInfo.id;
    // SAFETY: l'en-tête annonce le type et la taille de la structure qui le contient.
    if unsafe { DisplayConfigGetDeviceInfo(&mut white.header) } != 0 || white.SDRWhiteLevel == 0 {
        return None;
    }
    // Windows donne un multiple de 80 nits, multiplié par 1000.
    Some(white.SDRWhiteLevel as f32 / 1000.0 * SCRGB_WHITE_NITS)
}

fn source_name(path: &DISPLAYCONFIG_PATH_INFO) -> Option<[u16; 32]> {
    let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
        header: header(DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, mem::size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>()),
        ..Default::default()
    };
    source.header.adapterId = path.sourceInfo.adapterId;
    source.header.id = path.sourceInfo.id;
    // SAFETY: l'en-tête annonce le type et la taille de la structure qui le contient.
    (unsafe { DisplayConfigGetDeviceInfo(&mut source.header) } == 0).then_some(source.viewGdiDeviceName)
}

fn header(kind: DISPLAYCONFIG_DEVICE_INFO_TYPE, size: usize) -> DISPLAYCONFIG_DEVICE_INFO_HEADER {
    DISPLAYCONFIG_DEVICE_INFO_HEADER { r#type: kind, size: size as u32, ..Default::default() }
}
