//! AMD's AMF encoder (amfrt64.dll, shipped with the driver) in HEVC, tuned for the lowest latency.
//!
//! Experimental: written from the AMF SDK headers (GPUOpen, 1.5) without an AMD GPU at hand.
//! AMF's interfaces are tables of function pointers, laid out here as the headers' C part
//! declares them (`AMFContextVtbl`, `AMFComponentVtbl`…); only the entries used are typed.
//! AMF encodes HEVC in 4:2:0 only, from an NV12 or P010 texture of the capture's D3D11 device.
//! Same choices as NVENC: no B-frames, keyframe on request only (an IDR every 32767 frames at
//! most), VPS/SPS/PPS before each one, constant bitrate with a one-frame VBV buffer, and one
//! frame in flight: each frame is submitted, then its output awaited.

use std::ffi::c_void;
use std::ptr;
use std::thread;
use std::time::{Duration, Instant};

use miroar_protocol::video::{BitDepth, ChromaSampling};
use windows::Win32::Graphics::Direct3D11::ID3D11Texture2D;
use windows::core::{Interface, PCWSTR, w};

use super::color::{Colorimetry, VideoSurface};
use super::convert::{self, Converter};
use super::d3d;
use super::dll::Library;
use super::video::{EncodeTarget, FrameEncoder, OpenedEncoder};
use crate::fallback::Sampling;
use crate::media::MediaError;
use crate::recovery::Recovery;

type AmfResult = i32;

const AMF_OK: AmfResult = 0;
const AMF_EOF: AmfResult = 23;
const AMF_REPEAT: AmfResult = 24;
const AMF_INPUT_FULL: AmfResult = 25;
const AMF_NEED_MORE_INPUT: AmfResult = 44;

/// Oldest runtime asked for: HEVC 10-bit, output color properties and query timeout exist since.
const REQUESTED_VERSION: u64 = full_version(1, 4, 23);
const AMF_DX11_0: i32 = 110;
const AMF_SURFACE_NV12: i32 = 1;
const AMF_SURFACE_P010: i32 = 10;

const USAGE_ULTRA_LOW_LATENCY: i64 = 1;
const PROFILE_MAIN: i64 = 1;
const PROFILE_MAIN_10: i64 = 2;
const TIER_HIGH: i64 = 1;
const QUALITY_PRESET_SPEED: i64 = 10;
const RATE_CONTROL_CBR: i64 = 3;
const HEADER_INSERTION_IDR_ALIGNED: i64 = 2;
const PICTURE_TYPE_IDR: i64 = 2;
const OUTPUT_DATA_TYPE_IDR: i64 = 0;
/// Longest GOP the encoder takes: in practice, keyframes on request only.
const GOP_SIZE: i64 = i16::MAX as i64;
const COLOR_PROFILE_709: i64 = 1;
const COLOR_PROFILE_2020: i64 = 2;
/// Encoder wait inside QueryOutput, where the runtime supports it.
const QUERY_TIMEOUT_MS: i64 = 50;
const OUTPUT_TIMEOUT: Duration = Duration::from_secs(1);
const POLL_INTERVAL: Duration = Duration::from_micros(250);

const LOADED: &str = "AMF function tables are complete";

const fn full_version(major: u64, minor: u64, release: u64) -> u64 {
    (major << 48) | (minor << 32) | (release << 16)
}

#[repr(C)]
struct Guid {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

const IID_AMF_BUFFER: Guid =
    Guid { data1: 0xb04b7248, data2: 0xb6f0, data3: 0x4321, data4: [0xb6, 0x91, 0xba, 0xa4, 0x74, 0x0f, 0x9f, 0xcb] };

const VARIANT_BOOL: i32 = 1;
const VARIANT_INT64: i32 = 2;
const VARIANT_RATE: i32 = 7;

#[repr(C)]
#[derive(Clone, Copy)]
struct Rate {
    num: u32,
    den: u32,
}

/// `AMFVariantStruct`: a type tag, then a 16-byte union aligned on 8.
#[repr(C)]
#[derive(Clone, Copy)]
struct Variant {
    kind: i32,
    value: VariantValue,
}

#[repr(C)]
#[derive(Clone, Copy)]
union VariantValue {
    boolean: bool,
    int64: i64,
    rate: Rate,
    raw: [u64; 2],
}

const _: () = assert!(size_of::<Variant>() == 24);

impl Variant {
    const EMPTY: Self = Self { kind: 0, value: VariantValue { raw: [0; 2] } };

    const fn int(value: i64) -> Self {
        Self { kind: VARIANT_INT64, value: VariantValue { int64: value } }
    }

    const fn boolean(value: bool) -> Self {
        Self { kind: VARIANT_BOOL, value: VariantValue { boolean: value } }
    }

    const fn rate(num: u32, den: u32) -> Self {
        Self { kind: VARIANT_RATE, value: VariantValue { rate: Rate { num, den } } }
    }

    fn as_int(&self) -> Option<i64> {
        if self.kind != VARIANT_INT64 {
            return None;
        }
        // SAFETY: the tag says the 64-bit integer is the member set.
        Some(unsafe { self.value.int64 })
    }
}

/// An AMF object: its first field points to its function table.
#[repr(C)]
struct Object<V> {
    vtable: *const V,
}

type Fn0<R> = Option<unsafe extern "system" fn(*mut c_void) -> R>;

/// `AMFInterface` then `AMFPropertyStorage`: the start of every table but the factory's.
#[repr(C)]
struct StorageVtbl {
    acquire: Fn0<i32>,
    release: Fn0<i32>,
    query_interface: Option<unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> AmfResult>,
    set_property: Option<unsafe extern "system" fn(*mut c_void, PCWSTR, Variant) -> AmfResult>,
    get_property: Option<unsafe extern "system" fn(*mut c_void, PCWSTR, *mut Variant) -> AmfResult>,
    /// HasProperty, GetPropertyCount, GetPropertyAt, Clear, AddTo, CopyTo, AddObserver, RemoveObserver.
    _rest: [usize; 8],
}

#[repr(C)]
struct FactoryVtbl {
    create_context: Option<unsafe extern "system" fn(*mut Factory, *mut *mut Context) -> AmfResult>,
    create_component:
        Option<unsafe extern "system" fn(*mut Factory, *mut Context, PCWSTR, *mut *mut Component) -> AmfResult>,
}

#[repr(C)]
struct ContextVtbl {
    storage: StorageVtbl,
    terminate: Fn0<AmfResult>,
    /// InitDX9, GetDX9Device, LockDX9, UnlockDX9.
    _dx9: [usize; 4],
    init_dx11: Option<unsafe extern "system" fn(*mut c_void, *mut c_void, i32) -> AmfResult>,
    /// GetDX11Device, LockDX11, UnlockDX11; OpenCL (8), OpenGL (5), XV (4), Gralloc (4);
    /// AllocBuffer, AllocSurface, AllocAudioBuffer; CreateBufferFromHostNative,
    /// CreateSurfaceFromHostNative, CreateSurfaceFromDX9Native.
    _until_dx11_native: [usize; 30],
    create_surface_from_dx11_native:
        Option<unsafe extern "system" fn(*mut c_void, *mut c_void, *mut *mut Surface, *mut c_void) -> AmfResult>,
}

#[repr(C)]
struct ComponentVtbl {
    storage: StorageVtbl,
    /// AMFPropertyStorageEx: GetPropertiesInfoCount, GetPropertyInfo, GetPropertyInfoAt, ValidateProperty.
    _storage_ex: [usize; 4],
    init: Option<unsafe extern "system" fn(*mut c_void, i32, i32, i32) -> AmfResult>,
    _re_init: usize,
    terminate: Fn0<AmfResult>,
    _drain: usize,
    _flush: usize,
    submit_input: Option<unsafe extern "system" fn(*mut c_void, *mut c_void) -> AmfResult>,
    query_output: Option<unsafe extern "system" fn(*mut c_void, *mut *mut Data) -> AmfResult>,
}

#[repr(C)]
struct BufferVtbl {
    storage: StorageVtbl,
    /// AMFData: GetMemoryType, Duplicate, Convert, Interop, GetDataType, IsReusable, SetPts, GetPts,
    /// SetDuration, GetDuration; then AMFBuffer's SetSize.
    _data: [usize; 11],
    get_size: Fn0<usize>,
    get_native: Fn0<*mut c_void>,
}

type Factory = Object<FactoryVtbl>;
type Context = Object<ContextVtbl>;
type Component = Object<ComponentVtbl>;
type Surface = Object<StorageVtbl>;
type Data = Object<StorageVtbl>;
type Buffer = Object<BufferVtbl>;

type QueryVersion = unsafe extern "C" fn(*mut u64) -> AmfResult;
type Init = unsafe extern "C" fn(u64, *mut *mut Factory) -> AmfResult;

fn check(result: AmfResult, call: &str) -> Result<(), MediaError> {
    if result == AMF_OK { Ok(()) } else { Err(MediaError::Encoder(format!("{call}: {}", result_name(result)))) }
}

fn result_name(result: AmfResult) -> String {
    let name = match result {
        1 => "failure",
        4 => "invalid argument",
        6 => "out of memory",
        10 => "not supported",
        14 => "invalid format",
        17 => "no device",
        18 => "DirectX failed",
        29 => "invalid resolution",
        30 => "codec not supported",
        31 => "surface format not supported",
        32 => "surface must be shared",
        36 => "encoder not present",
        _ => return format!("AMF_RESULT {result}"),
    };
    name.to_owned()
}

/// Owned reference to an AMF object, released on drop.
struct Owned<V>(*mut Object<V>);

impl<V> Owned<V> {
    fn new(pointer: *mut Object<V>, call: &str) -> Result<Self, MediaError> {
        if pointer.is_null() {
            Err(MediaError::Encoder(format!("{call}: no object returned")))
        } else {
            Ok(Self(pointer))
        }
    }

    fn vtable(&self) -> &V {
        // SAFETY: a live AMF object always points to its table, which outlives it.
        unsafe { &*(*self.0).vtable }
    }

    fn raw(&self) -> *mut c_void {
        self.0.cast()
    }

    /// Every table starts with [`StorageVtbl`].
    fn storage(&self) -> &StorageVtbl {
        // SAFETY: all the tables used here are `repr(C)` and start with a `StorageVtbl`.
        unsafe { &*(*self.0).vtable.cast::<StorageVtbl>() }
    }

    fn set(&self, name: PCWSTR, value: Variant) -> AmfResult {
        // SAFETY: `name` is a static wide string; the variant is passed by value as the C header declares.
        unsafe { self.storage().set_property.expect(LOADED)(self.raw(), name, value) }
    }

    fn get(&self, name: PCWSTR) -> Option<Variant> {
        let mut value = Variant::EMPTY;
        // SAFETY: `value` lives during the call; an absent property leaves it empty.
        let result = unsafe { self.storage().get_property.expect(LOADED)(self.raw(), name, &mut value) };
        (result == AMF_OK).then_some(value)
    }
}

impl<V> Drop for Owned<V> {
    fn drop(&mut self) {
        // SAFETY: the reference held since creation; nothing uses the pointer afterwards.
        unsafe { self.storage().release.expect(LOADED)(self.raw()) };
    }
}

// SAFETY: AMF objects are not bound to the thread that created them; one thread uses them at a time.
unsafe impl<V> Send for Owned<V> {}

struct Runtime {
    factory: *mut Factory,
    version: u64,
    _library: Library,
}

// SAFETY: the factory is a process-wide singleton of the runtime, usable from any thread.
unsafe impl Send for Runtime {}

impl Runtime {
    fn load() -> Result<Self, MediaError> {
        let library = Library::load("amfrt64.dll").map_err(MediaError::Encoder)?;
        // SAFETY: types declared by core/Factory.h for these two entry points.
        let (query_version, init): (QueryVersion, Init) = unsafe {
            (
                library.symbol("AMFQueryVersion\0").map_err(MediaError::Encoder)?,
                library.symbol("AMFInit\0").map_err(MediaError::Encoder)?,
            )
        };
        let mut version = 0;
        // SAFETY: writes a u64.
        check(unsafe { query_version(&mut version) }, "AMFQueryVersion")?;
        if version < REQUESTED_VERSION {
            return Err(MediaError::Encoder(format!(
                "AMD driver too old: AMF {}, 1.4.23 required",
                version_text(version)
            )));
        }
        let mut factory = ptr::null_mut();
        // SAFETY: writes the runtime's factory, valid while the library stays loaded.
        check(unsafe { init(REQUESTED_VERSION, &mut factory) }, "AMFInit")?;
        if factory.is_null() {
            return Err(MediaError::Encoder("AMFInit: no factory returned".to_owned()));
        }
        Ok(Self { factory, version, _library: library })
    }

    fn factory(&self) -> &FactoryVtbl {
        // SAFETY: the factory and its table live as long as the library.
        unsafe { &*(*self.factory).vtable }
    }
}

fn version_text(version: u64) -> String {
    format!("{}.{}.{}", version >> 48, (version >> 32) & 0xFFFF, (version >> 16) & 0xFFFF)
}

/// Field order is drop order: the component, then the context, then the runtime that made them.
pub struct AmfEncoder {
    component: Owned<ComponentVtbl>,
    context: Owned<ContextVtbl>,
    input: ID3D11Texture2D,
    converter: Converter,
    last_qp: Option<u32>,
    _runtime: Runtime,
}

pub fn open(target: &EncodeTarget) -> Result<OpenedEncoder, MediaError> {
    let device = &target.gpu.device;
    d3d::protect_multithread(device)?;
    let runtime = Runtime::load()?;
    log::info!("AMF runtime {}", version_text(runtime.version));
    let context = create_context(&runtime, device.as_raw())?;
    let component = create_encoder(&runtime, &context)?;
    let mut refused = Vec::new();
    for sampling in target.ladder().into_iter().filter(|&(chroma, _)| chroma == ChromaSampling::Yuv420) {
        match initialize(&component, target, sampling) {
            Ok(()) => {
                let layout = target.layout(sampling)?;
                let surface = VideoSurface::of(sampling.0, sampling.1);
                let converter = Converter::for_video(
                    device,
                    &target.gpu.context,
                    target.source,
                    layout,
                    surface,
                    target.color_path(sampling.1),
                )?;
                let input = convert::encoder_texture(device, layout.width, layout.height, surface)?;
                let encoder = AmfEncoder { component, context, input, converter, last_qp: None, _runtime: runtime };
                return Ok(OpenedEncoder { encoder: Box::new(encoder), sampling });
            }
            Err(error) => {
                log::info!("AMF refused {sampling:?}: {error}");
                refused.push(error.to_string());
                // SAFETY: the component exists; terminating an uninitialized one is allowed.
                unsafe { component.vtable().terminate.expect(LOADED)(component.raw()) };
            }
        }
    }
    Err(MediaError::Encoder(format!("AMF refused every HEVC format: {}", refused.join("; "))))
}

fn create_context(runtime: &Runtime, device: *mut c_void) -> Result<Owned<ContextVtbl>, MediaError> {
    let mut context = ptr::null_mut();
    // SAFETY: the factory is valid; the context is released by `Owned`.
    check(unsafe { runtime.factory().create_context.expect(LOADED)(runtime.factory, &mut context) }, "CreateContext")?;
    let context = Owned::new(context, "CreateContext")?;
    // SAFETY: `device` is the capture's ID3D11Device, which outlives the context (see WindowsVideo).
    check(unsafe { context.vtable().init_dx11.expect(LOADED)(context.raw(), device, AMF_DX11_0) }, "InitDX11")?;
    Ok(context)
}

fn create_encoder(runtime: &Runtime, context: &Owned<ContextVtbl>) -> Result<Owned<ComponentVtbl>, MediaError> {
    let mut component = ptr::null_mut();
    let create = runtime.factory().create_component.expect(LOADED);
    // SAFETY: valid factory and context; the component is released by `Owned`.
    let result = unsafe { create(runtime.factory, context.0, w!("AMFVideoEncoderHW_HEVC"), &mut component) };
    check(result, "CreateComponent (HEVC encoder)")?;
    Owned::new(component, "CreateComponent")
}

/// Usage first: it resets every other property to its own defaults.
fn initialize(component: &Owned<ComponentVtbl>, target: &EncodeTarget, sampling: Sampling) -> Result<(), MediaError> {
    let (_, bit_depth) = sampling;
    let is_ten_bit = bit_depth == BitDepth::Ten;
    let bitrate = i64::from(target.requested.bitrate_kbps) * 1000;
    let fps = u32::from(target.requested.fps.max(1));
    let required = [
        (w!("HevcUsage"), Variant::int(USAGE_ULTRA_LOW_LATENCY)),
        (w!("HevcProfile"), Variant::int(if is_ten_bit { PROFILE_MAIN_10 } else { PROFILE_MAIN })),
        (w!("HevcColorBitDepth"), Variant::int(if is_ten_bit { 10 } else { 8 })),
        (w!("HevcRateControlMethod"), Variant::int(RATE_CONTROL_CBR)),
        (w!("HevcTargetBitrate"), Variant::int(bitrate)),
        (w!("HevcPeakBitrate"), Variant::int(bitrate)),
        (w!("HevcFrameRate"), Variant::rate(fps, 1)),
        (w!("HevcHeaderInsertionMode"), Variant::int(HEADER_INSERTION_IDR_ALIGNED)),
    ];
    for (name, value) in required {
        // SAFETY: `name` is a static wide string, valid for the conversion.
        check(component.set(name, value), &format!("property {}", unsafe { name.display() }))?;
    }
    for (name, value) in optional_properties(target, bitrate / i64::from(fps), is_ten_bit) {
        let result = component.set(name, value);
        if result != AMF_OK {
            // SAFETY: as above.
            log::debug!("AMF ignores {}: {}", unsafe { name.display() }, result_name(result));
        }
    }
    let format = if is_ten_bit { AMF_SURFACE_P010 } else { AMF_SURFACE_NV12 };
    let (width, height) = (target.width as i32, target.height as i32);
    // SAFETY: the component is configured; NV12 and P010 are the formats of the converter's texture.
    check(unsafe { component.vtable().init.expect(LOADED)(component.raw(), format, width, height) }, "Init")
}

/// Settings that older runtimes may not know: the stream works without them, less finely tuned.
fn optional_properties(target: &EncodeTarget, frame_bits: i64, is_ten_bit: bool) -> Vec<(PCWSTR, Variant)> {
    let is_hdr = target.colorimetry(if is_ten_bit { BitDepth::Ten } else { BitDepth::Eight }) == Colorimetry::Hdr10;
    let vui = if is_hdr { Colorimetry::Hdr10.vui() } else { Colorimetry::Sdr.vui() };
    let profile = if is_hdr { COLOR_PROFILE_2020 } else { COLOR_PROFILE_709 };
    vec![
        (w!("HevcTier"), Variant::int(TIER_HIGH)),
        (w!("HevcQualityPreset"), Variant::int(QUALITY_PRESET_SPEED)),
        (w!("LowLatencyInternal"), Variant::boolean(true)),
        (w!("HevcVBVBufferSize"), Variant::int(frame_bits)),
        (w!("HevcInitialVBVBufferFullness"), Variant::int(64)),
        (w!("HevcFillerDataEnable"), Variant::boolean(false)),
        (w!("HevcEnforceHRD"), Variant::boolean(true)),
        (w!("HevcGOPSize"), Variant::int(GOP_SIZE)),
        (w!("HevcGOPSPerIDR"), Variant::int(1)),
        (w!("HevcRateControlPreAnalysisEnable"), Variant::boolean(false)),
        (w!("HevcEnableVBAQ"), Variant::boolean(false)),
        (w!("HevcNominalRange"), Variant::boolean(false)),
        (w!("HevcInColorProfile"), Variant::int(profile)),
        (w!("HevcOutColorProfile"), Variant::int(profile)),
        (w!("HevcInColorPrimaries"), Variant::int(i64::from(vui.primaries))),
        (w!("HevcOutColorPrimaries"), Variant::int(i64::from(vui.primaries))),
        (w!("HevcInColorTransferChar"), Variant::int(i64::from(vui.transfer))),
        (w!("HevcOutColorTransferChar"), Variant::int(i64::from(vui.transfer))),
        (w!("HevcQueryTimeout"), Variant::int(QUERY_TIMEOUT_MS)),
    ]
}

impl AmfEncoder {
    fn wrap_input(&self) -> Result<Owned<StorageVtbl>, MediaError> {
        let mut surface = ptr::null_mut();
        let create = self.context.vtable().create_surface_from_dx11_native.expect(LOADED);
        // SAFETY: `input` lives as long as the encoder; no observer.
        let result = unsafe { create(self.context.raw(), self.input.as_raw(), &mut surface, ptr::null_mut()) };
        check(result, "CreateSurfaceFromDX11Native")?;
        Owned::new(surface, "CreateSurfaceFromDX11Native")
    }

    fn submit(&self, surface: &Owned<StorageVtbl>) -> Result<(), MediaError> {
        let submit_input = self.component.vtable().submit_input.expect(LOADED);
        let deadline = Instant::now() + OUTPUT_TIMEOUT;
        loop {
            // SAFETY: the surface is valid; AMF takes its own reference until the frame is encoded.
            match unsafe { submit_input(self.component.raw(), surface.raw()) } {
                AMF_OK | AMF_NEED_MORE_INPUT => return Ok(()),
                AMF_INPUT_FULL if Instant::now() < deadline => thread::sleep(POLL_INTERVAL),
                result => return check(result, "SubmitInput"),
            }
        }
    }

    fn wait_output(&self) -> Result<Owned<StorageVtbl>, MediaError> {
        let query_output = self.component.vtable().query_output.expect(LOADED);
        let deadline = Instant::now() + OUTPUT_TIMEOUT;
        loop {
            let mut data = ptr::null_mut();
            // SAFETY: on success, `data` holds a reference that `Owned` releases.
            let result = unsafe { query_output(self.component.raw(), &mut data) };
            match result {
                AMF_OK if !data.is_null() => return Owned::new(data, "QueryOutput"),
                AMF_OK | AMF_REPEAT if Instant::now() < deadline => thread::sleep(POLL_INTERVAL),
                AMF_OK | AMF_REPEAT | AMF_EOF => {
                    return Err(MediaError::Encoder("AMF returned no frame within a second".to_owned()));
                }
                result => return Err(MediaError::Encoder(format!("QueryOutput: {}", result_name(result)))),
            }
        }
    }

    /// Copies the bitstream into `out`; returns `true` for a keyframe.
    fn read_output(&mut self, data: &Owned<StorageVtbl>, out: &mut Vec<u8>) -> Result<bool, MediaError> {
        let mut buffer = ptr::null_mut();
        let query_interface = data.storage().query_interface.expect(LOADED);
        // SAFETY: an encoder's output is an AMFBuffer; the new reference is released by `Owned`.
        check(unsafe { query_interface(data.raw(), &IID_AMF_BUFFER, &mut buffer) }, "QueryInterface (AMFBuffer)")?;
        let buffer: Owned<BufferVtbl> = Owned::new(buffer.cast::<Buffer>(), "QueryInterface (AMFBuffer)")?;
        // SAFETY: valid buffer; its memory stays readable while the reference is held.
        let (size, native) = unsafe {
            (
                buffer.vtable().get_size.expect(LOADED)(buffer.raw()),
                buffer.vtable().get_native.expect(LOADED)(buffer.raw()),
            )
        };
        out.clear();
        if !native.is_null() {
            // SAFETY: AMF guarantees `size` readable bytes at `native` for the buffer's lifetime.
            out.extend_from_slice(unsafe { std::slice::from_raw_parts(native.cast::<u8>(), size) });
        }
        self.last_qp = buffer.get(w!("HevcStatisticsFeedbackAvgQP")).and_then(|qp| qp.as_int()).map(|qp| qp as u32);
        let data_type = buffer.get(w!("HevcOutputDataType")).and_then(|value| value.as_int());
        Ok(data_type == Some(OUTPUT_DATA_TYPE_IDR))
    }
}

impl FrameEncoder for AmfEncoder {
    fn converter(&mut self) -> &mut Converter {
        &mut self.converter
    }

    fn encode(&mut self, recovery: Recovery, out: &mut Vec<u8>) -> Result<bool, MediaError> {
        let force_keyframe = recovery.is_needed();
        self.converter.copy_to(&self.input);
        let surface = self.wrap_input()?;
        if force_keyframe {
            check(surface.set(w!("HevcForcePictureType"), Variant::int(PICTURE_TYPE_IDR)), "HevcForcePictureType")?;
            surface.set(w!("HevcInsertHeader"), Variant::boolean(true));
        }
        surface.set(w!("HevcStatisticsFeedback"), Variant::boolean(true));
        self.submit(&surface)?;
        drop(surface);
        let data = self.wait_output()?;
        self.read_output(&data, out)
    }

    fn last_qp(&self) -> Option<u32> {
        self.last_qp
    }
}

impl Drop for AmfEncoder {
    fn drop(&mut self) {
        // SAFETY: valid objects; termination before release, as the AMF samples do.
        unsafe {
            self.component.vtable().terminate.expect(LOADED)(self.component.raw());
            self.context.vtable().terminate.expect(LOADED)(self.context.raw());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_pack_like_the_header_macro() {
        assert_eq!(full_version(1, 4, 23), 0x0001_0004_0017_0000);
        assert_eq!(version_text(full_version(1, 5, 3)), "1.5.3");
    }

    #[test]
    fn variants_carry_their_tag() {
        assert_eq!(Variant::int(42).as_int(), Some(42));
        assert_eq!(Variant::boolean(true).as_int(), None);
    }
}
