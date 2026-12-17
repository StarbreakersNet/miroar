//! Encodeur NVENC (nvEncodeAPI64.dll, livrée avec le pilote) en HEVC, réglé pour la latence la plus basse.
//!
//! Mode synchrone, sans image B ni anticipation, GOP infini : une image clé à l'ouverture et sur
//! demande seulement (perte côté client). VPS, SPS et PPS précèdent chaque image clé. Débit
//! constant avec un tampon VBV d'une image : aucune image ne dépasse sa part du débit.
//! La session est ouverte sur le contexte CUDA de [`super::cuda`] et lit son tampon.

use std::ffi::{CStr, c_void};
use std::ptr;

use miroar_protocol::video::{BitDepth, ChromaSampling};

use super::color::{Colorimetry, PlaneLayout};
use super::cuda::{CuContext, CuDevicePtr};
use super::dll::Library;
use super::nvenc_sys::*;
use crate::media::MediaError;

/// Pilote 531.61 ou plus récent (Windows) pour l'API 12.1.
const REQUIRED_API: u32 = (NVENCAPI_MAJOR_VERSION << 4) | NVENCAPI_MINOR_VERSION;

const CODEC_HEVC: GUID = guid(0x790cdc88, 0x4522, 0x4d7b, [0x94, 0x25, 0xbd, 0xa9, 0x97, 0x5f, 0x76, 0x03]);
const PROFILE_MAIN: GUID = guid(0xb514c39a, 0xb55b, 0x40fa, [0x87, 0x8f, 0xf1, 0x25, 0x3b, 0x4d, 0xfd, 0xec]);
const PROFILE_MAIN10: GUID = guid(0xfa4d2b6c, 0x3a5b, 0x411a, [0x80, 0x18, 0x0a, 0x3f, 0x5e, 0x3c, 0x9b, 0xe5]);
/// « Format range extensions » : seul profil HEVC qui porte le 4:4:4.
const PROFILE_FREXT: GUID = guid(0x51ec32b5, 0x1b4c, 0x453c, [0x9c, 0xbd, 0xb6, 0x16, 0xbd, 0x62, 0x13, 0x41]);
/// P1, le plus rapide : à 4K 165 i/s en 4:4:4, le débit d'images de NVENC compte plus que l'efficacité.
const PRESET_P1: GUID = guid(0xfc0a8d3e, 0x45f8, 0x4cf8, [0x80, 0xc7, 0x29, 0x88, 0x71, 0x59, 0x0e, 0xbf]);

const LOADED: &str = "fonction vérifiée au chargement";

const fn guid(data1: u32, data2: u16, data3: u16, data4: [u8; 8]) -> GUID {
    GUID { Data1: data1, Data2: data2, Data3: data3, Data4: data4 }
}

const fn struct_version(version: u32) -> u32 {
    NVENCAPI_VERSION | (version << 16) | (0x7 << 28)
}

/// Les structures marquées ainsi dans nvEncodeAPI.h portent en plus le bit 31.
const fn struct_version_ext(version: u32) -> u32 {
    struct_version(version) | (1 << 31)
}

type GetMaxSupportedVersion = unsafe extern "system" fn(*mut u32) -> NVENCSTATUS;
type CreateInstance = unsafe extern "system" fn(*mut NV_ENCODE_API_FUNCTION_LIST) -> NVENCSTATUS;

pub struct Api {
    functions: Box<NV_ENCODE_API_FUNCTION_LIST>,
    _library: Library,
}

impl Api {
    pub fn load() -> Result<Self, MediaError> {
        let library = Library::load("nvEncodeAPI64.dll").map_err(MediaError::Encoder)?;
        // SAFETY: types déclarés par nvEncodeAPI.h pour ces deux points d'entrée.
        let (max_version, create): (GetMaxSupportedVersion, CreateInstance) = unsafe {
            (
                library.symbol("NvEncodeAPIGetMaxSupportedVersion\0").map_err(MediaError::Encoder)?,
                library.symbol("NvEncodeAPICreateInstance\0").map_err(MediaError::Encoder)?,
            )
        };
        let mut supported = 0;
        // SAFETY: écrit un u32.
        check(unsafe { max_version(&mut supported) }, "NvEncodeAPIGetMaxSupportedVersion")?;
        if supported < REQUIRED_API {
            return Err(MediaError::Encoder(format!(
                "pilote NVIDIA trop ancien : API NVENC {}.{}, {}.{} requise",
                supported >> 4,
                supported & 0xF,
                NVENCAPI_MAJOR_VERSION,
                NVENCAPI_MINOR_VERSION
            )));
        }
        let mut functions = Box::new(NV_ENCODE_API_FUNCTION_LIST { version: struct_version(2), ..Default::default() });
        // SAFETY: `functions` est une liste vide à la bonne version, que le pilote remplit.
        check(unsafe { create(&mut *functions) }, "NvEncodeAPICreateInstance")?;
        let api = Self { functions, _library: library };
        api.check_loaded()?;
        Ok(api)
    }

    fn check_loaded(&self) -> Result<(), MediaError> {
        let f = &self.functions;
        let loaded = [
            f.nvEncOpenEncodeSessionEx.is_some(),
            f.nvEncGetEncodeCaps.is_some(),
            f.nvEncGetEncodePresetConfigEx.is_some(),
            f.nvEncInitializeEncoder.is_some(),
            f.nvEncCreateBitstreamBuffer.is_some(),
            f.nvEncDestroyBitstreamBuffer.is_some(),
            f.nvEncRegisterResource.is_some(),
            f.nvEncUnregisterResource.is_some(),
            f.nvEncMapInputResource.is_some(),
            f.nvEncUnmapInputResource.is_some(),
            f.nvEncEncodePicture.is_some(),
            f.nvEncLockBitstream.is_some(),
            f.nvEncUnlockBitstream.is_some(),
            f.nvEncDestroyEncoder.is_some(),
            f.nvEncGetLastErrorString.is_some(),
        ];
        if loaded.contains(&false) {
            return Err(MediaError::Encoder("nvEncodeAPI64.dll incomplète".to_owned()));
        }
        Ok(())
    }
}

fn check(status: NVENCSTATUS, call: &str) -> Result<(), MediaError> {
    if status == NV_ENC_SUCCESS {
        Ok(())
    } else {
        Err(MediaError::Encoder(format!("{call} : {}", status_name(status))))
    }
}

fn status_name(status: NVENCSTATUS) -> String {
    match status {
        NV_ENC_ERR_NO_ENCODE_DEVICE => "aucune carte capable d'encoder".to_owned(),
        NV_ENC_ERR_UNSUPPORTED_DEVICE => "carte non prise en charge".to_owned(),
        NV_ENC_ERR_OUT_OF_MEMORY => "mémoire de la carte épuisée".to_owned(),
        NV_ENC_ERR_INVALID_PARAM => "paramètre refusé".to_owned(),
        NV_ENC_ERR_UNSUPPORTED_PARAM => "réglage non pris en charge par cette carte".to_owned(),
        NV_ENC_ERR_INCOMPATIBLE_CLIENT_KEY | NV_ENC_ERR_INVALID_VERSION => "version d'API refusée".to_owned(),
        NV_ENC_ERR_ENCODER_BUSY => "encodeur occupé (trop de sessions ouvertes ?)".to_owned(),
        other => format!("NVENCSTATUS {other}"),
    }
}

/// Ce que la carte sait encoder en HEVC, lu avant de choisir le format.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Capabilities {
    pub yuv444: bool,
    pub ten_bits: bool,
    pub max_width: u32,
    pub max_height: u32,
}

impl Capabilities {
    /// Le format demandé, ramené à ce que la carte encode.
    pub fn clamp(self, chroma: ChromaSampling, bit_depth: BitDepth) -> (ChromaSampling, BitDepth) {
        let chroma = if self.yuv444 { chroma } else { ChromaSampling::Yuv420 };
        let bit_depth = if self.ten_bits { bit_depth } else { BitDepth::Eight };
        (chroma, bit_depth)
    }

    pub fn fits(self, width: u32, height: u32) -> bool {
        width <= self.max_width && height <= self.max_height
    }
}

pub struct Settings {
    pub layout: PlaneLayout,
    pub colorimetry: Colorimetry,
    pub fps: u16,
    pub bitrate_kbps: u32,
}

impl Settings {
    fn buffer_format(&self) -> NV_ENC_BUFFER_FORMAT {
        match (self.layout.chroma, self.layout.bit_depth) {
            (ChromaSampling::Yuv444, BitDepth::Ten) => NV_ENC_BUFFER_FORMAT_YUV444_10BIT,
            (ChromaSampling::Yuv444, BitDepth::Eight) => NV_ENC_BUFFER_FORMAT_YUV444,
            (ChromaSampling::Yuv420, BitDepth::Ten) => NV_ENC_BUFFER_FORMAT_YUV420_10BIT,
            (ChromaSampling::Yuv420, BitDepth::Eight) => NV_ENC_BUFFER_FORMAT_NV12,
        }
    }

    fn profile(&self) -> GUID {
        match (self.layout.chroma, self.layout.bit_depth) {
            (ChromaSampling::Yuv444, _) => PROFILE_FREXT,
            (ChromaSampling::Yuv420, BitDepth::Ten) => PROFILE_MAIN10,
            (ChromaSampling::Yuv420, BitDepth::Eight) => PROFILE_MAIN,
        }
    }

    fn bitrate(&self) -> u32 {
        self.bitrate_kbps.saturating_mul(1000)
    }

    /// Tampon VBV d'une seule image.
    fn vbv_bits(&self) -> u32 {
        self.bitrate() / u32::from(self.fps.max(1))
    }
}

pub struct Encoder {
    api: Api,
    session: *mut c_void,
    bitstream: NV_ENC_OUTPUT_PTR,
    registered: NV_ENC_REGISTERED_PTR,
    buffer_format: NV_ENC_BUFFER_FORMAT,
    width: u32,
    height: u32,
    pitch: u32,
    frame_index: u32,
    last_qp: u32,
}

// SAFETY: la session NVENC ne dépend pas du fil appelant ; un seul fil s'en sert à la fois (`&mut self`).
unsafe impl Send for Encoder {}

impl Encoder {
    pub fn open(api: Api, context: CuContext) -> Result<Self, MediaError> {
        let mut params = NV_ENC_OPEN_ENCODE_SESSION_EX_PARAMS {
            version: struct_version(1),
            deviceType: NV_ENC_DEVICE_TYPE_CUDA,
            device: context,
            apiVersion: NVENCAPI_VERSION,
            ..Default::default()
        };
        let mut session = ptr::null_mut();
        let open = api.functions.nvEncOpenEncodeSessionEx.expect(LOADED);
        // SAFETY: `context` est un contexte CUDA valide, qui survit à la session (voir l'ordre des champs de la capture).
        check(unsafe { open(&mut params, &mut session) }, "nvEncOpenEncodeSessionEx")?;
        Ok(Self {
            api,
            session,
            bitstream: ptr::null_mut(),
            registered: ptr::null_mut(),
            buffer_format: NV_ENC_BUFFER_FORMAT_UNDEFINED,
            width: 0,
            height: 0,
            pitch: 0,
            frame_index: 0,
            last_qp: 0,
        })
    }

    pub fn capabilities(&self) -> Result<Capabilities, MediaError> {
        Ok(Capabilities {
            yuv444: self.capability(NV_ENC_CAPS_SUPPORT_YUV444_ENCODE)? != 0,
            ten_bits: self.capability(NV_ENC_CAPS_SUPPORT_10BIT_ENCODE)? != 0,
            max_width: self.capability(NV_ENC_CAPS_WIDTH_MAX)?.max(0) as u32,
            max_height: self.capability(NV_ENC_CAPS_HEIGHT_MAX)?.max(0) as u32,
        })
    }

    fn capability(&self, capability: NV_ENC_CAPS) -> Result<i32, MediaError> {
        let mut param = NV_ENC_CAPS_PARAM { version: struct_version(1), capsToQuery: capability, ..Default::default() };
        let mut value = 0;
        let get_caps = self.api.functions.nvEncGetEncodeCaps.expect(LOADED);
        // SAFETY: session ouverte ; `param` et `value` vivent pendant l'appel.
        let status = unsafe { get_caps(self.session, CODEC_HEVC, &mut param, &mut value) };
        self.check(status, "nvEncGetEncodeCaps")?;
        Ok(value)
    }

    /// Prépare la session et enregistre `buffer`, le tampon CUDA dont chaque image est encodée.
    pub fn initialize(&mut self, settings: &Settings, buffer: CuDevicePtr, pitch: u32) -> Result<(), MediaError> {
        let mut config = self.preset_config()?;
        configure(&mut config, settings);
        let (width, height) = (settings.layout.width, settings.layout.height);
        let mut params = NV_ENC_INITIALIZE_PARAMS {
            version: struct_version_ext(6),
            encodeGUID: CODEC_HEVC,
            presetGUID: PRESET_P1,
            encodeWidth: width,
            encodeHeight: height,
            darWidth: width,
            darHeight: height,
            frameRateNum: u32::from(settings.fps),
            frameRateDen: 1,
            enableEncodeAsync: 0,
            enablePTD: 1,
            encodeConfig: &mut config,
            maxEncodeWidth: width,
            maxEncodeHeight: height,
            tuningInfo: NV_ENC_TUNING_INFO_ULTRA_LOW_LATENCY,
            ..Default::default()
        };
        let initialize = self.api.functions.nvEncInitializeEncoder.expect(LOADED);
        // SAFETY: `params` et `config`, qu'il désigne, vivent pendant l'appel.
        self.check(unsafe { initialize(self.session, &mut params) }, "nvEncInitializeEncoder")?;
        self.create_bitstream()?;
        self.buffer_format = settings.buffer_format();
        (self.width, self.height, self.pitch) = (width, height, pitch);
        self.register(buffer)
    }

    fn preset_config(&self) -> Result<NV_ENC_CONFIG, MediaError> {
        let mut preset = NV_ENC_PRESET_CONFIG {
            version: struct_version_ext(4),
            presetCfg: NV_ENC_CONFIG { version: struct_version_ext(8), ..Default::default() },
            ..Default::default()
        };
        let get_preset = self.api.functions.nvEncGetEncodePresetConfigEx.expect(LOADED);
        // SAFETY: session ouverte ; `preset` vit pendant l'appel.
        let status = unsafe {
            get_preset(self.session, CODEC_HEVC, PRESET_P1, NV_ENC_TUNING_INFO_ULTRA_LOW_LATENCY, &mut preset)
        };
        self.check(status, "nvEncGetEncodePresetConfigEx")?;
        Ok(preset.presetCfg)
    }

    fn create_bitstream(&mut self) -> Result<(), MediaError> {
        let mut params = NV_ENC_CREATE_BITSTREAM_BUFFER { version: struct_version(1), ..Default::default() };
        let create = self.api.functions.nvEncCreateBitstreamBuffer.expect(LOADED);
        // SAFETY: session initialisée ; le tampon est détruit dans Drop.
        self.check(unsafe { create(self.session, &mut params) }, "nvEncCreateBitstreamBuffer")?;
        self.bitstream = params.bitstreamBuffer;
        Ok(())
    }

    fn register(&mut self, buffer: CuDevicePtr) -> Result<(), MediaError> {
        let mut params = NV_ENC_REGISTER_RESOURCE {
            version: struct_version(4),
            resourceType: NV_ENC_INPUT_RESOURCE_TYPE_CUDADEVICEPTR,
            width: self.width,
            height: self.height,
            pitch: self.pitch,
            resourceToRegister: buffer as *mut c_void,
            bufferFormat: self.buffer_format,
            bufferUsage: NV_ENC_INPUT_IMAGE,
            ..Default::default()
        };
        let register = self.api.functions.nvEncRegisterResource.expect(LOADED);
        // SAFETY: `buffer` est un tampon CUDA du contexte de la session, libéré après le Drop de l'encodeur.
        self.check(unsafe { register(self.session, &mut params) }, "nvEncRegisterResource")?;
        self.registered = params.registeredResource;
        Ok(())
    }

    /// Encode le contenu actuel du tampon CUDA dans `out` ; rend `true` pour une image clé.
    pub fn encode(&mut self, force_keyframe: bool, out: &mut Vec<u8>) -> Result<bool, MediaError> {
        let mut map = NV_ENC_MAP_INPUT_RESOURCE {
            version: struct_version(4),
            registeredResource: self.registered,
            ..Default::default()
        };
        let map_input = self.api.functions.nvEncMapInputResource.expect(LOADED);
        // SAFETY: ressource enregistrée dans `initialize` ; libérée par nvEncUnmapInputResource ci-dessous.
        self.check(unsafe { map_input(self.session, &mut map) }, "nvEncMapInputResource")?;
        let encoded = self.encode_mapped(map.mappedResource, map.mappedBufferFmt, force_keyframe, out);
        let unmap = self.api.functions.nvEncUnmapInputResource.expect(LOADED);
        // SAFETY: `mappedResource` vient de la projection ci-dessus ; l'encodage synchrone est terminé.
        let unmapped = unsafe { unmap(self.session, map.mappedResource) };
        let is_keyframe = encoded?;
        self.check(unmapped, "nvEncUnmapInputResource")?;
        Ok(is_keyframe)
    }

    fn encode_mapped(
        &mut self,
        input: NV_ENC_INPUT_PTR,
        format: NV_ENC_BUFFER_FORMAT,
        force_keyframe: bool,
        out: &mut Vec<u8>,
    ) -> Result<bool, MediaError> {
        let flags = if force_keyframe { NV_ENC_PIC_FLAG_FORCEIDR | NV_ENC_PIC_FLAG_OUTPUT_SPSPPS } else { 0 };
        let mut picture = NV_ENC_PIC_PARAMS {
            version: struct_version_ext(6),
            inputWidth: self.width,
            inputHeight: self.height,
            encodePicFlags: flags as u32,
            frameIdx: self.frame_index,
            inputTimeStamp: u64::from(self.frame_index),
            inputBuffer: input,
            outputBitstream: self.bitstream,
            bufferFmt: format,
            pictureStruct: NV_ENC_PIC_STRUCT_FRAME,
            ..Default::default()
        };
        self.frame_index = self.frame_index.wrapping_add(1);
        let encode = self.api.functions.nvEncEncodePicture.expect(LOADED);
        // SAFETY: `input` est projetée, `bitstream` créé dans `initialize` ; mode synchrone, sans image B.
        self.check(unsafe { encode(self.session, &mut picture) }, "nvEncEncodePicture")?;
        self.read_bitstream(out)
    }

    /// QP moyen de la dernière image : plus il est bas, plus l'image est fidèle.
    pub fn last_qp(&self) -> u32 {
        self.last_qp
    }

    fn read_bitstream(&mut self, out: &mut Vec<u8>) -> Result<bool, MediaError> {
        let mut lock = NV_ENC_LOCK_BITSTREAM {
            version: struct_version_ext(1),
            outputBitstream: self.bitstream,
            ..Default::default()
        };
        let lock_bitstream = self.api.functions.nvEncLockBitstream.expect(LOADED);
        // SAFETY: `bitstream` vient de recevoir une image ; déverrouillé juste après la copie.
        self.check(unsafe { lock_bitstream(self.session, &mut lock) }, "nvEncLockBitstream")?;
        out.clear();
        if !lock.bitstreamBufferPtr.is_null() {
            // SAFETY: NVENC garantit `bitstreamSizeInBytes` octets lisibles tant que le tampon est verrouillé.
            let data = unsafe {
                std::slice::from_raw_parts(lock.bitstreamBufferPtr as *const u8, lock.bitstreamSizeInBytes as usize)
            };
            out.extend_from_slice(data);
        }
        let unlock = self.api.functions.nvEncUnlockBitstream.expect(LOADED);
        // SAFETY: verrouillé ci-dessus ; `data` n'est plus utilisé.
        self.check(unsafe { unlock(self.session, self.bitstream) }, "nvEncUnlockBitstream")?;
        self.last_qp = lock.frameAvgQP;
        Ok(lock.pictureType == NV_ENC_PIC_TYPE_IDR)
    }

    /// Ajoute le message du pilote, plus précis que le code d'erreur.
    fn check(&self, status: NVENCSTATUS, call: &str) -> Result<(), MediaError> {
        check(status, call).map_err(|error| match self.last_error() {
            Some(detail) => MediaError::Encoder(format!("{error} ({detail})")),
            None => error,
        })
    }

    fn last_error(&self) -> Option<String> {
        let last_error = self.api.functions.nvEncGetLastErrorString.expect(LOADED);
        // SAFETY: rend une chaîne C gérée par le pilote, valable jusqu'au prochain appel sur la session.
        let message = unsafe { last_error(self.session) };
        if message.is_null() {
            return None;
        }
        // SAFETY: chaîne non nulle terminée par `\0`, copiée aussitôt.
        let text = unsafe { CStr::from_ptr(message) }.to_string_lossy().trim().to_owned();
        (!text.is_empty()).then_some(text)
    }
}

/// Réglages appliqués par-dessus le préréglage P1 « latence ultra-basse ».
fn configure(config: &mut NV_ENC_CONFIG, settings: &Settings) {
    config.profileGUID = settings.profile();
    config.gopLength = NVENC_INFINITE_GOPLENGTH;
    config.frameIntervalP = 1;
    let rc = &mut config.rcParams;
    rc.rateControlMode = NV_ENC_PARAMS_RC_CBR;
    rc.averageBitRate = settings.bitrate();
    rc.maxBitRate = settings.bitrate();
    rc.vbvBufferSize = settings.vbv_bits();
    rc.vbvInitialDelay = settings.vbv_bits();
    rc.multiPass = NV_ENC_MULTI_PASS_DISABLED;
    rc.set_zeroReorderDelay(1);
    rc.set_enableLookahead(0);
    rc.lowDelayKeyFrameScale = 1;
    // SAFETY: le codec est HEVC (CODEC_HEVC) : `hevcConfig` est le membre actif de l'union.
    let hevc = unsafe { &mut config.encodeCodecConfig.hevcConfig };
    hevc.set_chromaFormatIDC(match settings.layout.chroma {
        ChromaSampling::Yuv444 => 3,
        ChromaSampling::Yuv420 => 1,
    });
    hevc.set_pixelBitDepthMinus8(settings.layout.bits() - 8);
    hevc.set_repeatSPSPPS(1);
    hevc.idrPeriod = NVENC_INFINITE_GOPLENGTH;
    let vui = &mut hevc.hevcVUIParameters;
    vui.videoSignalTypePresentFlag = 1;
    vui.videoFormat = NV_ENC_VUI_VIDEO_FORMAT_UNSPECIFIED;
    vui.videoFullRangeFlag = 0;
    vui.colourDescriptionPresentFlag = 1;
    let color = settings.colorimetry.vui();
    vui.colourPrimaries = color.primaries as NV_ENC_VUI_COLOR_PRIMARIES;
    vui.transferCharacteristics = color.transfer as NV_ENC_VUI_TRANSFER_CHARACTERISTIC;
    vui.colourMatrix = color.matrix as NV_ENC_VUI_MATRIX_COEFFS;
}

impl Drop for Encoder {
    fn drop(&mut self) {
        let f = &self.api.functions;
        if !self.registered.is_null() {
            // SAFETY: enregistrée dans `register`, plus projetée.
            let status = unsafe { f.nvEncUnregisterResource.expect(LOADED)(self.session, self.registered) };
            log_failure(status, "nvEncUnregisterResource");
        }
        if !self.bitstream.is_null() {
            // SAFETY: créé dans `create_bitstream`, plus verrouillé.
            let status = unsafe { f.nvEncDestroyBitstreamBuffer.expect(LOADED)(self.session, self.bitstream) };
            log_failure(status, "nvEncDestroyBitstreamBuffer");
        }
        // SAFETY: session ouverte dans `open` ; plus aucune ressource ne s'y rattache.
        let status = unsafe { f.nvEncDestroyEncoder.expect(LOADED)(self.session) };
        log_failure(status, "nvEncDestroyEncoder");
    }
}

fn log_failure(status: NVENCSTATUS, call: &str) {
    if let Err(error) = check(status, call) {
        log::warn!("fermeture de NVENC : {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(chroma: ChromaSampling, bit_depth: BitDepth) -> Settings {
        Settings {
            layout: PlaneLayout::new(3840, 1080, chroma, bit_depth).unwrap(),
            colorimetry: Colorimetry::Sdr,
            fps: 165,
            bitrate_kbps: 500_000,
        }
    }

    #[test]
    fn struct_versions_match_the_header_macros() {
        assert_eq!(struct_version(1), 0x7101_000C);
        assert_eq!(struct_version_ext(6), 0xF106_000C);
    }

    #[test]
    fn yuv444_ten_bits_use_the_range_extensions_profile() {
        let target = settings(ChromaSampling::Yuv444, BitDepth::Ten);
        assert_eq!(target.buffer_format(), NV_ENC_BUFFER_FORMAT_YUV444_10BIT);
        assert_eq!(target.profile().Data1, PROFILE_FREXT.Data1);
        assert_eq!(settings(ChromaSampling::Yuv420, BitDepth::Ten).profile().Data1, PROFILE_MAIN10.Data1);
    }

    #[test]
    fn vbv_holds_one_frame() {
        let target = settings(ChromaSampling::Yuv444, BitDepth::Ten);
        assert_eq!(target.bitrate(), 500_000_000);
        assert_eq!(target.vbv_bits(), 500_000_000 / 165);
    }

    #[test]
    fn capabilities_lower_the_format_to_what_the_card_encodes() {
        let no_yuv444 = Capabilities { yuv444: false, ten_bits: true, max_width: 8192, max_height: 8192 };
        assert_eq!(no_yuv444.clamp(ChromaSampling::Yuv444, BitDepth::Ten), (ChromaSampling::Yuv420, BitDepth::Ten));
        assert!(no_yuv444.fits(3840, 2160));
        assert!(!Capabilities { max_width: 4096, ..no_yuv444 }.fits(7680, 2160));
    }
}
