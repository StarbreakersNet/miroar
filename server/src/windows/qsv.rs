//! Intel's Quick Sync encoder through oneVPL, in HEVC, tuned for the lowest latency.
//!
//! Experimental: written from the oneVPL headers (2.17) without an Intel GPU at hand.
//! The oneVPL runtime (libmfx64-gen.dll: Iris Xe, Arc and later GPUs) comes with the driver, in
//! the driver store: its folder is in the GPU's registry key, where the oneVPL dispatcher finds
//! it too. The encoder reads the frame from a D3D11 texture that a frame allocator of ours hands
//! over (as FFmpeg does). Arc GPUs encode HEVC 4:4:4 (AYUV, Y410) with their low-power encoder.
//! Same choices as NVENC: no B-frames, keyframe on request only, VPS/SPS/PPS before each one,
//! constant bitrate with a one-frame VBV buffer, one frame in flight.

use std::ffi::c_void;
use std::path::PathBuf;
use std::ptr;
use std::thread;
use std::time::{Duration, Instant};

use miroar_protocol::video::{BitDepth, ChromaSampling};
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    CM_GETIDLIST_FILTER_CLASS, CM_GETIDLIST_FILTER_PRESENT, CM_Get_Device_ID_List_SizeW, CM_Get_Device_ID_ListW,
    CM_LOCATE_DEVNODE_NORMAL, CM_Locate_DevNodeW, CM_Open_DevNode_Key, CM_REGISTRY_SOFTWARE, CR_SUCCESS,
    RegDisposition_OpenExisting,
};
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::Graphics::Direct3D11::ID3D11Texture2D;
use windows::Win32::System::Registry::{HKEY, KEY_READ, RegCloseKey, RegQueryValueExW};
use windows::core::{Interface, PCWSTR, w};

use super::color::VideoSurface;
use super::convert::{self, Converter};
use super::d3d;
use super::dll::Library;
use super::video::{EncodeTarget, FrameEncoder, OpenedEncoder};
use super::vpl_sys::*;
use crate::fallback::Sampling;
use crate::media::MediaError;
use crate::recovery::Recovery;

const RUNTIME_DLL: &str = "libmfx64-gen.dll";
/// `GUID_DEVCLASS_DISPLAY`: display adapters, in the device manager.
const DISPLAY_CLASS: PCWSTR = w!("{4d36e968-e325-11ce-bfc1-08002be10318}");
const INTEL_DEVICE_PREFIX: &str = "PCI\\VEN_8086&DEV_";
/// HEVC frame dimensions are a multiple of 16 for Intel encoders; the cropped part is not shown.
const ALIGNMENT: u32 = 16;
const SYNC_TIMEOUT_MS: u32 = 1000;
const BUSY_TIMEOUT: Duration = Duration::from_secs(1);
const BUSY_RETRY: Duration = Duration::from_micros(250);

type Initialize = unsafe extern "system" fn(mfxInitializationParam, *mut mfxSession) -> mfxStatus;
type Close = unsafe extern "system" fn(mfxSession) -> mfxStatus;
type QueryVersion = unsafe extern "system" fn(mfxSession, *mut mfxVersion) -> mfxStatus;
type SetHandle = unsafe extern "system" fn(mfxSession, mfxHandleType, mfxHDL) -> mfxStatus;
type SetFrameAllocator = unsafe extern "system" fn(mfxSession, *mut mfxFrameAllocator) -> mfxStatus;
type SyncOperation = unsafe extern "system" fn(mfxSession, mfxSyncPoint, u32) -> mfxStatus;
type EncodeInit = unsafe extern "system" fn(mfxSession, *mut mfxVideoParam) -> mfxStatus;
type EncodeClose = unsafe extern "system" fn(mfxSession) -> mfxStatus;
type EncodeFrame = unsafe extern "system" fn(
    mfxSession,
    *mut mfxEncodeCtrl,
    *mut mfxFrameSurface1,
    *mut mfxBitstream,
    *mut mfxSyncPoint,
) -> mfxStatus;

struct Functions {
    initialize: Initialize,
    close: Close,
    query_version: QueryVersion,
    set_handle: SetHandle,
    set_frame_allocator: SetFrameAllocator,
    sync_operation: SyncOperation,
    encode_init: EncodeInit,
    encode_close: EncodeClose,
    encode_frame: EncodeFrame,
}

impl Functions {
    fn load(library: &Library) -> Result<Self, String> {
        // SAFETY: each type is the one mfxsession.h, mfxvideo.h or mfxsession.h declare for this symbol
        // (MFX_CDECL, the only convention on x64).
        unsafe {
            Ok(Self {
                initialize: library.symbol("MFXInitialize\0")?,
                close: library.symbol("MFXClose\0")?,
                query_version: library.symbol("MFXQueryVersion\0")?,
                set_handle: library.symbol("MFXVideoCORE_SetHandle\0")?,
                set_frame_allocator: library.symbol("MFXVideoCORE_SetFrameAllocator\0")?,
                sync_operation: library.symbol("MFXVideoCORE_SyncOperation\0")?,
                encode_init: library.symbol("MFXVideoENCODE_Init\0")?,
                encode_close: library.symbol("MFXVideoENCODE_Close\0")?,
                encode_frame: library.symbol("MFXVideoENCODE_EncodeFrameAsync\0")?,
            })
        }
    }
}

fn check(status: mfxStatus, call: &str) -> Result<(), MediaError> {
    if status >= MFX_ERR_NONE { Ok(()) } else { Err(MediaError::Encoder(format!("{call}: {}", status_name(status)))) }
}

fn status_name(status: mfxStatus) -> String {
    let name = match status {
        MFX_ERR_UNKNOWN => "unknown error",
        MFX_ERR_NULL_PTR => "null pointer",
        MFX_ERR_UNSUPPORTED => "not supported",
        MFX_ERR_MEMORY_ALLOC => "out of memory",
        MFX_ERR_NOT_ENOUGH_BUFFER => "bitstream buffer too small",
        MFX_ERR_INVALID_HANDLE => "invalid handle",
        MFX_ERR_NOT_INITIALIZED => "not initialized",
        MFX_ERR_NOT_FOUND => "not found",
        MFX_ERR_DEVICE_FAILED => "device failed",
        MFX_ERR_INVALID_VIDEO_PARAM => "invalid video parameters",
        MFX_ERR_INCOMPATIBLE_VIDEO_PARAM => "incompatible video parameters",
        MFX_ERR_DEVICE_LOST => "device lost",
        _ => return format!("mfxStatus {status}"),
    };
    name.to_owned()
}

/// The runtime's folder, as the Intel driver writes it in the GPU's registry key.
fn driver_store_dir(device_id: u32) -> Option<PathBuf> {
    let flags = CM_GETIDLIST_FILTER_CLASS | CM_GETIDLIST_FILTER_PRESENT;
    let mut len = 0;
    // SAFETY: `len` is written; `DISPLAY_CLASS` is a static wide string.
    if unsafe { CM_Get_Device_ID_List_SizeW(&mut len, DISPLAY_CLASS, flags) } != CR_SUCCESS {
        return None;
    }
    let mut ids = vec![0u16; len as usize];
    // SAFETY: `ids` holds the size just announced.
    if unsafe { CM_Get_Device_ID_ListW(DISPLAY_CLASS, &mut ids, flags) } != CR_SUCCESS {
        return None;
    }
    let wanted = format!("{INTEL_DEVICE_PREFIX}{device_id:04X}");
    ids.split(|&unit| unit == 0)
        .filter(|id| String::from_utf16_lossy(id).to_ascii_uppercase().starts_with(&wanted))
        .find_map(registry_dir)
}

fn registry_dir(instance_id: &[u16]) -> Option<PathBuf> {
    let id: Vec<u16> = instance_id.iter().copied().chain([0]).collect();
    let mut node = 0;
    // SAFETY: `id` is a `\0`-terminated instance ID from the list above.
    if unsafe { CM_Locate_DevNodeW(&mut node, PCWSTR(id.as_ptr()), CM_LOCATE_DEVNODE_NORMAL) } != CR_SUCCESS {
        return None;
    }
    let mut key = HKEY::default();
    // SAFETY: `node` was just located; the key is closed below.
    let opened = unsafe {
        CM_Open_DevNode_Key(node, KEY_READ.0, 0, RegDisposition_OpenExisting, &mut key, CM_REGISTRY_SOFTWARE)
    };
    if opened != CR_SUCCESS {
        return None;
    }
    let mut path = vec![0u16; 1024];
    let mut size = (path.len() * 2) as u32;
    // SAFETY: `path` holds `size` bytes; the key is open.
    let read = unsafe {
        RegQueryValueExW(key, w!("DriverStorePathForVPL"), None, None, Some(path.as_mut_ptr().cast()), Some(&mut size))
    };
    // SAFETY: opened above, closed once.
    unsafe {
        let _ = RegCloseKey(key);
    }
    if read != ERROR_SUCCESS {
        return None;
    }
    let len = path.iter().position(|&unit| unit == 0).unwrap_or(path.len());
    Some(PathBuf::from(String::from_utf16_lossy(&path[..len])))
}

fn load_runtime(device_id: u32) -> Result<Library, MediaError> {
    match driver_store_dir(device_id) {
        Some(dir) => Library::load_path(&dir.join(RUNTIME_DLL), RUNTIME_DLL).map_err(MediaError::Encoder),
        None => Library::load(RUNTIME_DLL).map_err(|error| {
            MediaError::Encoder(format!(
                "oneVPL runtime not found (Intel GPUs before Iris Xe are not supported, or the driver is too old): {error}"
            ))
        }),
    }
}

/// The session, closed on drop.
struct Session {
    handle: mfxSession,
    functions: Functions,
    is_encoder_open: bool,
    _library: Library,
}

impl Session {
    fn open(target: &EncodeTarget) -> Result<Self, MediaError> {
        let library = load_runtime(target.gpu.device_id)?;
        let functions = Functions::load(&library).map_err(MediaError::Encoder)?;
        let params = mfxInitializationParam {
            AccelerationMode: MFX_ACCEL_MODE_VIA_D3D11,
            VendorImplID: target.gpu.vendor_index,
            ..Default::default()
        };
        let mut handle = ptr::null_mut();
        // SAFETY: `params` is passed by value; the session is closed in Drop.
        check(unsafe { (functions.initialize)(params, &mut handle) }, "MFXInitialize")?;
        let session = Self { handle, functions, is_encoder_open: false, _library: library };
        let mut version = mfxVersion::default();
        // SAFETY: open session; `version` is written.
        check(unsafe { (session.functions.query_version)(session.handle, &mut version) }, "MFXQueryVersion")?;
        // SAFETY: both views of the union are plain integers.
        let (major, minor) = unsafe { (version.__bindgen_anon_1.Major, version.__bindgen_anon_1.Minor) };
        log::info!("oneVPL runtime {major}.{minor}");
        let device = target.gpu.device.as_raw();
        // SAFETY: the capture's D3D11 device outlives the session (see WindowsVideo's field order).
        check(unsafe { (session.functions.set_handle)(session.handle, MFX_HANDLE_D3D11_DEVICE, device) }, "SetHandle")?;
        Ok(session)
    }

    fn close_encoder(&mut self) {
        if std::mem::take(&mut self.is_encoder_open) {
            // SAFETY: the encoder was initialized on this session.
            unsafe { (self.functions.encode_close)(self.handle) };
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.close_encoder();
        // SAFETY: opened in `open`; nothing uses it afterwards.
        unsafe { (self.functions.close)(self.handle) };
    }
}

/// The encoder's parameters and the extension buffers they point to, at a stable address.
struct Params {
    video: mfxVideoParam,
    coding: mfxExtCodingOption,
    coding2: mfxExtCodingOption2,
    coding3: mfxExtCodingOption3,
    signal: mfxExtVideoSignalInfo,
    buffers: [*mut mfxExtBuffer; 4],
}

const fn ext_header<T>(id: u32) -> mfxExtBuffer {
    mfxExtBuffer { BufferId: id, BufferSz: size_of::<T>() as u32 }
}

const fn align(value: u32) -> u16 {
    (value.div_ceil(ALIGNMENT) * ALIGNMENT) as u16
}

/// Rates in kbit/s and sizes in KB are 16-bit: above 65535, they are divided by a common multiplier.
fn brc_multiplier(largest: u32) -> u16 {
    largest.div_ceil(u32::from(u16::MAX)).max(1) as u16
}

fn params(target: &EncodeTarget, (chroma, bit_depth): Sampling, is_low_power: bool) -> Box<Params> {
    let mut params = Box::new(Params {
        video: mfxVideoParam::default(),
        coding: mfxExtCodingOption {
            Header: ext_header::<mfxExtCodingOption>(MFX_EXTBUFF_CODING_OPTION as u32),
            ..Default::default()
        },
        coding2: mfxExtCodingOption2 {
            Header: ext_header::<mfxExtCodingOption2>(MFX_EXTBUFF_CODING_OPTION2 as u32),
            ..Default::default()
        },
        coding3: mfxExtCodingOption3 {
            Header: ext_header::<mfxExtCodingOption3>(MFX_EXTBUFF_CODING_OPTION3 as u32),
            ..Default::default()
        },
        signal: mfxExtVideoSignalInfo {
            Header: ext_header::<mfxExtVideoSignalInfo>(MFX_EXTBUFF_VIDEO_SIGNAL_INFO as u32),
            ..Default::default()
        },
        buffers: [ptr::null_mut(); 4],
    });
    let on = MFX_CODINGOPTION_ON as u16;
    let off = MFX_CODINGOPTION_OFF as u16;
    let is_444 = chroma == ChromaSampling::Yuv444;
    let bits: u16 = if bit_depth == BitDepth::Ten { 10 } else { 8 };

    params.coding.AUDelimiter = off;
    params.coding.PicTimingSEI = off;
    params.coding.VuiNalHrdParameters = off;
    params.coding2.RepeatPPS = off;
    params.coding2.BRefType = MFX_B_REF_OFF as u16;
    params.coding2.AdaptiveI = off;
    params.coding2.AdaptiveB = off;
    params.coding3.LowDelayBRC = on;
    let chroma_format = if is_444 { MFX_CHROMAFORMAT_YUV444 } else { MFX_CHROMAFORMAT_YUV420 } as u16;
    params.coding3.TargetChromaFormatPlus1 = chroma_format + 1;
    params.coding3.TargetBitDepthLuma = bits;
    params.coding3.TargetBitDepthChroma = bits;
    let vui = target.colorimetry(bit_depth).vui();
    params.signal.VideoFormat = 5;
    params.signal.VideoFullRange = 0;
    params.signal.ColourDescriptionPresent = 1;
    params.signal.ColourPrimaries = vui.primaries as u16;
    params.signal.TransferCharacteristics = vui.transfer as u16;
    params.signal.MatrixCoefficients = vui.matrix as u16;

    let video = &mut params.video;
    video.AsyncDepth = 1;
    video.IOPattern = MFX_IOPATTERN_IN_VIDEO_MEMORY as u16;
    // SAFETY: `mfx` is the active member for an encoder; plain integers.
    let mfx = unsafe { &mut video.__bindgen_anon_1.mfx };
    mfx.CodecId = MFX_CODEC_HEVC as u32;
    mfx.CodecProfile = match (is_444, bit_depth) {
        (true, _) => MFX_PROFILE_HEVC_REXT,
        (false, BitDepth::Ten) => MFX_PROFILE_HEVC_MAIN10,
        (false, BitDepth::Eight) => MFX_PROFILE_HEVC_MAIN,
    } as u16;
    mfx.CodecLevel = (MFX_LEVEL_HEVC_62 | MFX_TIER_HEVC_HIGH) as u16;
    mfx.LowPower = if is_low_power { on } else { off };
    set_rate_control(mfx, target);
    set_frame_info(&mut mfx.FrameInfo, target, chroma_format, bit_depth);

    let Params { coding, coding2, coding3, signal, buffers, .. } = &mut *params;
    *buffers = [
        (coding as *mut mfxExtCodingOption).cast(),
        (coding2 as *mut mfxExtCodingOption2).cast(),
        (coding3 as *mut mfxExtCodingOption3).cast(),
        (signal as *mut mfxExtVideoSignalInfo).cast(),
    ];
    params.video.ExtParam = params.buffers.as_mut_ptr();
    params.video.NumExtParam = params.buffers.len() as u16;
    params
}

fn set_rate_control(mfx: &mut mfxInfoMFX, target: &EncodeTarget) {
    let fps = u32::from(target.requested.fps.max(1));
    let kbps = target.requested.bitrate_kbps.max(1);
    let frame_kb = (kbps / 8 / fps).max(1);
    let multiplier = brc_multiplier(kbps);
    mfx.BRCParamMultiplier = multiplier;
    // SAFETY: the first member of the union holds the encoder's rate control; plain integers.
    let rc = unsafe { &mut mfx.__bindgen_anon_1.__bindgen_anon_1 };
    rc.TargetUsage = MFX_TARGETUSAGE_BEST_SPEED as u16;
    rc.GopPicSize = u16::MAX;
    rc.GopRefDist = 1;
    rc.IdrInterval = 0;
    rc.NumRefFrame = 1;
    rc.RateControlMethod = MFX_RATECONTROL_CBR as u16;
    let scaled = |value: u32| (value / u32::from(multiplier)).clamp(1, u32::from(u16::MAX)) as u16;
    rc.BufferSizeInKB = scaled(frame_kb);
    rc.__bindgen_anon_1.InitialDelayInKB = scaled(frame_kb);
    rc.__bindgen_anon_2.TargetKbps = scaled(kbps);
    rc.__bindgen_anon_3.MaxKbps = scaled(kbps);
}

fn set_frame_info(info: &mut mfxFrameInfo, target: &EncodeTarget, chroma_format: u16, bit_depth: BitDepth) {
    let surface = VideoSurface::of(
        if chroma_format == MFX_CHROMAFORMAT_YUV444 as u16 { ChromaSampling::Yuv444 } else { ChromaSampling::Yuv420 },
        bit_depth,
    );
    info.FourCC = match surface {
        VideoSurface::Nv12 => MFX_FOURCC_NV12,
        VideoSurface::P010 => MFX_FOURCC_P010,
        VideoSurface::Ayuv => MFX_FOURCC_AYUV,
        VideoSurface::Y410 => MFX_FOURCC_Y410,
    } as u32;
    info.ChromaFormat = chroma_format;
    let bits = if bit_depth == BitDepth::Ten { 10 } else { 8 };
    info.BitDepthLuma = bits;
    info.BitDepthChroma = bits;
    info.Shift = u16::from(surface == VideoSurface::P010);
    info.FrameRateExtN = u32::from(target.requested.fps.max(1));
    info.FrameRateExtD = 1;
    info.PicStruct = MFX_PICSTRUCT_PROGRESSIVE as u16;
    // SAFETY: the first member of the union holds the dimensions; plain integers.
    let size = unsafe { &mut info.__bindgen_anon_1.__bindgen_anon_1 };
    size.Width = align(target.width);
    size.Height = align(target.height);
    size.CropW = target.width as u16;
    size.CropH = target.height as u16;
}

/// The frame allocator: the encoder only ever gets the texture of [`QsvEncoder::input`], whose
/// handle pair is the frame's `MemId`. Its own frames, it allocates itself.
unsafe extern "system" fn alloc(
    _this: mfxHDL,
    request: *mut mfxFrameAllocRequest,
    response: *mut mfxFrameAllocResponse,
) -> mfxStatus {
    // SAFETY: the runtime passes valid pointers.
    let (request, response) = unsafe { (&*request, &mut *response) };
    let external = (MFX_MEMTYPE_EXTERNAL_FRAME | MFX_MEMTYPE_FROM_ENCODE) as u16;
    if request.Type & external != external {
        return MFX_ERR_UNSUPPORTED;
    }
    response.mids = ptr::null_mut();
    response.NumFrameActual = 0;
    MFX_ERR_NONE
}

unsafe extern "system" fn lock(_this: mfxHDL, _mid: mfxMemId, _data: *mut mfxFrameData) -> mfxStatus {
    MFX_ERR_UNSUPPORTED
}

unsafe extern "system" fn get_hdl(_this: mfxHDL, mid: mfxMemId, handle: *mut mfxHDL) -> mfxStatus {
    // SAFETY: `mid` is the `mfxHDLPair` of `QsvEncoder::pair`; for D3D11, `handle` points to a pair too.
    unsafe {
        let source = &*mid.cast::<mfxHDLPair>();
        let target = &mut *handle.cast::<mfxHDLPair>();
        target.first = source.first;
        if source.second as usize != MFX_INFINITE as usize {
            target.second = source.second;
        }
    }
    MFX_ERR_NONE
}

unsafe extern "system" fn free(_this: mfxHDL, _response: *mut mfxFrameAllocResponse) -> mfxStatus {
    MFX_ERR_NONE
}

/// Field order is drop order: the session (encoder closed first) before the frame it reads.
pub struct QsvEncoder {
    session: Session,
    _allocator: Box<mfxFrameAllocator>,
    _params: Box<Params>,
    surface: Box<mfxFrameSurface1>,
    _pair: Box<mfxHDLPair>,
    input: ID3D11Texture2D,
    bitstream: mfxBitstream,
    buffer: Vec<u8>,
    converter: Converter,
}

// SAFETY: a oneVPL session is not bound to the thread that opened it, and the raw pointers in the
// session's structures only point into this encoder; one thread uses it at a time.
unsafe impl Send for QsvEncoder {}

pub fn open(target: &EncodeTarget) -> Result<OpenedEncoder, MediaError> {
    d3d::protect_multithread(&target.gpu.device)?;
    let mut session = Session::open(target)?;
    let mut allocator = Box::new(mfxFrameAllocator {
        pthis: ptr::null_mut(),
        Alloc: Some(alloc),
        Lock: Some(lock),
        Unlock: Some(lock),
        GetHDL: Some(get_hdl),
        Free: Some(free),
        ..Default::default()
    });
    // SAFETY: the allocator is boxed and kept in the encoder, which outlives the session's use of it.
    let set = unsafe { (session.functions.set_frame_allocator)(session.handle, &mut *allocator) };
    check(set, "SetFrameAllocator")?;
    let mut refused = Vec::new();
    for sampling in target.ladder() {
        for is_low_power in [true, false] {
            let mut params = params(target, sampling, is_low_power);
            // SAFETY: `params` and its extension buffers live during the call.
            let status = unsafe { (session.functions.encode_init)(session.handle, &mut params.video) };
            if status >= MFX_ERR_NONE {
                session.is_encoder_open = true;
                if is_low_power {
                    log::info!("Quick Sync encodes {sampling:?} with its low-power encoder");
                }
                return finish(session, allocator, params, target, sampling);
            }
            log::info!("Quick Sync refused {sampling:?} (low power {is_low_power}): {}", status_name(status));
            refused.push(status_name(status));
            session.close_encoder();
        }
    }
    refused.dedup();
    Err(MediaError::Encoder(format!("Quick Sync refused every HEVC format: {}", refused.join("; "))))
}

fn finish(
    session: Session,
    allocator: Box<mfxFrameAllocator>,
    params: Box<Params>,
    target: &EncodeTarget,
    sampling: Sampling,
) -> Result<OpenedEncoder, MediaError> {
    let device = &target.gpu.device;
    let layout = target.layout(sampling)?;
    let surface_format = VideoSurface::of(sampling.0, sampling.1);
    let converter = Converter::for_video(
        device,
        &target.gpu.context,
        target.source,
        layout,
        surface_format,
        target.color_path(sampling.1),
    )?;
    let (width, height) = (u32::from(align(target.width)), u32::from(align(target.height)));
    let input = convert::encoder_texture(device, width, height, surface_format)?;
    let is_render_target = surface_format != VideoSurface::Y410;
    let second = if is_render_target { MFX_INFINITE as usize } else { 0 };
    let mut pair = Box::new(mfxHDLPair { first: input.as_raw(), second: second as *mut c_void });
    let mut surface = Box::new(mfxFrameSurface1::default());
    // SAFETY: `mfx` is the member `params` set; copied as is.
    surface.Info = unsafe { params.video.__bindgen_anon_1.mfx.FrameInfo };
    surface.Data.MemId = (&mut *pair as *mut mfxHDLPair).cast();
    let buffer = vec![0u8; (width * height * 4) as usize];
    let encoder = QsvEncoder {
        session,
        _allocator: allocator,
        _params: params,
        surface,
        _pair: pair,
        input,
        bitstream: mfxBitstream::default(),
        buffer,
        converter,
    };
    Ok(OpenedEncoder { encoder: Box::new(encoder), sampling })
}

impl QsvEncoder {
    fn submit(&mut self, force_keyframe: bool) -> Result<Option<mfxSyncPoint>, MediaError> {
        let mut control = mfxEncodeCtrl {
            FrameType: (MFX_FRAMETYPE_I | MFX_FRAMETYPE_REF | MFX_FRAMETYPE_IDR) as u16,
            ..Default::default()
        };
        let control = if force_keyframe { &mut control as *mut mfxEncodeCtrl } else { ptr::null_mut() };
        self.bitstream.Data = self.buffer.as_mut_ptr();
        self.bitstream.MaxLength = self.buffer.len() as u32;
        self.bitstream.DataOffset = 0;
        self.bitstream.DataLength = 0;
        let deadline = Instant::now() + BUSY_TIMEOUT;
        loop {
            let mut sync = ptr::null_mut();
            // SAFETY: the session is initialized; surface, bitstream and control live during the call,
            // and until SyncOperation for the first two (one frame in flight).
            let status = unsafe {
                (self.session.functions.encode_frame)(
                    self.session.handle,
                    control,
                    &mut *self.surface,
                    &mut self.bitstream,
                    &mut sync,
                )
            };
            match status {
                MFX_WRN_DEVICE_BUSY if Instant::now() < deadline => thread::sleep(BUSY_RETRY),
                MFX_ERR_MORE_DATA => return Ok(None),
                status if status >= MFX_ERR_NONE && !sync.is_null() => return Ok(Some(sync)),
                status => {
                    return Err(MediaError::Encoder(format!("EncodeFrameAsync: {}", status_name(status))));
                }
            }
        }
    }
}

impl FrameEncoder for QsvEncoder {
    fn converter(&mut self) -> &mut Converter {
        &mut self.converter
    }

    fn encode(&mut self, recovery: Recovery, out: &mut Vec<u8>) -> Result<bool, MediaError> {
        let force_keyframe = recovery.is_needed();
        self.converter.copy_to(&self.input);
        out.clear();
        let Some(sync) = self.submit(force_keyframe)? else {
            return Ok(false);
        };
        let sync_operation = self.session.functions.sync_operation;
        // SAFETY: `sync` comes from the submission above.
        check(unsafe { sync_operation(self.session.handle, sync, SYNC_TIMEOUT_MS) }, "SyncOperation")?;
        let start = self.bitstream.DataOffset as usize;
        out.extend_from_slice(&self.buffer[start..start + self.bitstream.DataLength as usize]);
        Ok(self.bitstream.FrameType & MFX_FRAMETYPE_IDR as u16 != 0)
    }

    fn last_qp(&self) -> Option<u32> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rates_above_16_bits_use_a_multiplier() {
        assert_eq!(brc_multiplier(50_000), 1);
        assert_eq!(brc_multiplier(800_000), 13);
        assert!(800_000 / 13 <= u32::from(u16::MAX));
    }

    #[test]
    fn dimensions_align_to_16() {
        assert_eq!((align(3840), align(1080), align(2160)), (3840, 1088, 2160));
    }
}
