//! HEVC decoding with VideoToolbox, on the Mac's hardware decoder.
//!
//! NVENC sends Annex B; VideoToolbox wants a format description built from the VPS,
//! SPS and PPS, then length-prefixed units. The session is recreated when the parameter
//! sets change (new resolution) or when the system invalidates it (sleep, GPU
//! change). Decoded frames stay in video memory (IOSurface) and go to the renderer.

use std::ffi::c_void;
use std::ptr::{self, NonNull};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use miroar_protocol::fec::CompleteFrame;
use miroar_protocol::now_us;
use miroar_protocol::video::{BitDepth, ChromaSampling, VideoFormat};
use objc2_core_foundation::{CFBoolean, CFDictionary, CFNumber, CFRetained, CFString, CFType};
use objc2_core_media::{
    CMBlockBuffer, CMFormatDescription, CMSampleBuffer, CMTime, CMVideoFormatDescriptionCreateFromHEVCParameterSets,
    kCMBlockBufferAssureMemoryNowFlag,
};
use objc2_core_video::{
    CVImageBuffer, kCVPixelBufferIOSurfacePropertiesKey, kCVPixelBufferMetalCompatibilityKey,
    kCVPixelBufferPixelFormatTypeKey, kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange,
    kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange, kCVPixelFormatType_444YpCbCr8BiPlanarVideoRange,
    kCVPixelFormatType_444YpCbCr10BiPlanarVideoRange,
};
use objc2_video_toolbox::{
    VTDecodeFrameFlags, VTDecodeInfoFlags, VTDecompressionOutputCallbackRecord, VTDecompressionSession,
    VTSessionSetProperty, kVTDecompressionPropertyKey_RealTime, kVTInvalidSessionErr, kVTVideoDecoderBadDataErr,
    kVTVideoDecoderSpecification_EnableHardwareAcceleratedVideoDecoder,
};

use super::frame::{DecodedFrame, FrameContext, FrameSlot};
use crate::annexb::{self, LENGTH_PREFIX, ParameterSets};
use crate::platform::OutputError;

/// Shared with the VideoToolbox callback, which runs on a system thread.
struct Shared {
    slot: Arc<FrameSlot>,
    decode_us: AtomicU64,
    decoded: AtomicU64,
    has_failed: AtomicBool,
}

pub struct DecodeCounts(Arc<Shared>);

impl DecodeCounts {
    /// Frames decoded since the last call, and average time from the frame received to the frame decoded.
    pub fn take(&self) -> (u64, Option<f64>) {
        let count = self.0.decoded.swap(0, Ordering::AcqRel);
        let total = self.0.decode_us.swap(0, Ordering::AcqRel);
        (count, (count > 0).then_some(total as f64 / count as f64 / 1000.0))
    }
}

pub struct Decoder {
    shared: Arc<Shared>,
    pixel_format: u32,
    active: Option<ActiveSession>,
    parameter_sets: Option<ParameterSets>,
    sample: Vec<u8>,
}

impl Decoder {
    pub fn new(format: &VideoFormat, slot: Arc<FrameSlot>) -> Self {
        let shared = Arc::new(Shared {
            slot,
            decode_us: AtomicU64::new(0),
            decoded: AtomicU64::new(0),
            has_failed: AtomicBool::new(false),
        });
        Self {
            shared,
            pixel_format: output_pixel_format(format),
            active: None,
            parameter_sets: None,
            sample: Vec::with_capacity(1 << 20),
        }
    }

    pub fn decode(&mut self, frame: &CompleteFrame, context: FrameContext) -> Result<(), OutputError> {
        if self.shared.has_failed.swap(false, Ordering::AcqRel) && !frame.is_keyframe {
            return Err(OutputError::NeedKeyframe);
        }
        if frame.is_keyframe {
            self.update_session(&frame.data)?;
        }
        let Some(active) = &self.active else {
            return Err(OutputError::NeedKeyframe);
        };
        annexb::to_length_prefixed(&frame.data, &mut self.sample);
        if self.sample.is_empty() {
            return Ok(());
        }
        let sample = sample_buffer(&self.sample, &active.format)?;
        match active.decode(&sample, context) {
            0 => Ok(()),
            status if status == kVTInvalidSessionErr => {
                log::warn!("VideoToolbox session invalidated by the system, recreating it");
                self.active = None;
                Err(OutputError::NeedKeyframe)
            }
            status if status == kVTVideoDecoderBadDataErr => Err(OutputError::NeedKeyframe),
            status => Err(OutputError::Failed(format!("VideoToolbox: error {status}"))),
        }
    }

    /// What the decoder outputs, readable from another thread.
    pub fn counts(&self) -> DecodeCounts {
        DecodeCounts(self.shared.clone())
    }

    fn update_session(&mut self, data: &[u8]) -> Result<(), OutputError> {
        let Some(sets) = ParameterSets::find(data) else {
            return Ok(());
        };
        if self.active.is_some() && self.parameter_sets.as_ref() == Some(&sets) {
            return Ok(());
        }
        self.active = None;
        let format = format_description(&sets)?;
        let active = ActiveSession::new(format.clone(), self.pixel_format, &self.shared)
            .or_else(|status| {
                log::warn!(
                    "Output format {:?} refused ({status}), using the decoder's native format",
                    self.pixel_format
                );
                ActiveSession::new(format, 0, &self.shared)
            })
            .map_err(|status| OutputError::Failed(format!("VideoToolbox refused this stream: error {status}")))?;
        self.active = Some(active);
        self.parameter_sets = Some(sets);
        Ok(())
    }
}

struct ActiveSession {
    session: CFRetained<VTDecompressionSession>,
    format: CFRetained<CMFormatDescription>,
    /// `Arc<Shared>` handed to VideoToolbox, taken back after the session is invalidated.
    refcon: *const Shared,
}

// SAFETY: a VideoToolbox session and its format description can be used from any
// thread; `Decoder` only accesses them through `&mut`, so from one thread at a time.
unsafe impl Send for ActiveSession {}

impl ActiveSession {
    /// `pixel_format` at 0: the decoder's native format.
    fn new(format: CFRetained<CMFormatDescription>, pixel_format: u32, shared: &Arc<Shared>) -> Result<Self, i32> {
        let refcon = Arc::into_raw(shared.clone());
        let record = VTDecompressionOutputCallbackRecord {
            decompressionOutputCallback: Some(on_decoded),
            decompressionOutputRefCon: refcon.cast_mut().cast(),
        };
        let mut session: *mut VTDecompressionSession = ptr::null_mut();
        // SAFETY: the dictionaries and the description live during the call; `refcon` stays valid
        // until `Drop`, after the session is invalidated.
        let status = unsafe {
            VTDecompressionSession::create(
                None,
                &format,
                Some(decoder_specification().as_opaque()),
                Some(image_attributes(pixel_format).as_opaque()),
                &record,
                NonNull::from(&mut session),
            )
        };
        let Some(session) = NonNull::new(session).filter(|_| status == 0) else {
            // SAFETY: the session was not created, VideoToolbox does not keep `refcon`.
            drop(unsafe { Arc::from_raw(refcon) });
            return Err(status);
        };
        // SAFETY: `create` returns a session the caller must release.
        let session = unsafe { CFRetained::from_raw(session) };
        set_real_time(&session);
        Ok(Self { session, format, refcon })
    }

    /// The output callback takes `context` back; after an error it may not run, and leaks it.
    fn decode(&self, sample: &CMSampleBuffer, context: FrameContext) -> i32 {
        let mut info = VTDecodeInfoFlags(0);
        let context = Box::into_raw(Box::new(context));
        // SAFETY: `sample` is a ready buffer, retained by VideoToolbox until the frame comes out;
        // asynchronous decoding returns right away, without holding up packet reception.
        unsafe {
            self.session.decode_frame(
                sample,
                VTDecodeFrameFlags::Frame_EnableAsynchronousDecompression,
                context.cast(),
                &mut info,
            )
        }
    }
}

impl Drop for ActiveSession {
    fn drop(&mut self) {
        // SAFETY: after the wait and the invalidation, VideoToolbox no longer calls `on_decoded`,
        // the handed-over reference can be taken back.
        unsafe {
            self.session.wait_for_asynchronous_frames();
            self.session.invalidate();
            drop(Arc::from_raw(self.refcon));
        }
    }
}

/// Called by VideoToolbox for each decoded (or dropped) frame.
unsafe extern "C-unwind" fn on_decoded(
    refcon: *mut c_void,
    submitted: *mut c_void,
    status: i32,
    flags: VTDecodeInfoFlags,
    image: *mut CVImageBuffer,
    _presentation: CMTime,
    _duration: CMTime,
) {
    // SAFETY: `refcon` is the `Arc<Shared>` kept by `ActiveSession` while the session lives.
    let shared = unsafe { &*refcon.cast::<Shared>() };
    // SAFETY: `submitted` is the box made by `ActiveSession::decode` for this frame, called back once.
    let context = *unsafe { Box::from_raw(submitted.cast::<FrameContext>()) };
    let decoded_us = now_us();
    let elapsed = decoded_us.saturating_sub(context.times.received_us);
    let is_dropped = flags.0 & VTDecodeInfoFlags::FrameDropped.0 != 0;
    match NonNull::new(image) {
        Some(image) if status == 0 && !is_dropped => {
            shared.decode_us.fetch_add(elapsed, Ordering::Relaxed);
            shared.decoded.fetch_add(1, Ordering::Relaxed);
            // SAFETY: the image is only lent during the call; retaining it keeps it for rendering.
            let image = unsafe { CFRetained::retain(image) };
            shared.slot.put(DecodedFrame { image, context, decoded_us });
        }
        _ => shared.has_failed.store(true, Ordering::Release),
    }
}

/// The output format that avoids a conversion: the one the decoder produces for this stream.
/// NVENC encodes in limited ("video") range.
fn output_pixel_format(format: &VideoFormat) -> u32 {
    match (format.chroma, format.bit_depth) {
        (ChromaSampling::Yuv444, BitDepth::Ten) => kCVPixelFormatType_444YpCbCr10BiPlanarVideoRange,
        (ChromaSampling::Yuv444, BitDepth::Eight) => kCVPixelFormatType_444YpCbCr8BiPlanarVideoRange,
        (ChromaSampling::Yuv420, BitDepth::Ten) => kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange,
        (ChromaSampling::Yuv420, BitDepth::Eight) => kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange,
    }
}

fn format_description(sets: &ParameterSets) -> Result<CFRetained<CMFormatDescription>, OutputError> {
    let slices = sets.as_slices();
    let pointers = slices.map(|set| NonNull::from(set).cast::<u8>());
    let sizes = slices.map(<[u8]>::len);
    let mut description: *const CMFormatDescription = ptr::null();
    // SAFETY: three pointers and three sizes valid during the call; CoreMedia copies the data.
    let status = unsafe {
        CMVideoFormatDescriptionCreateFromHEVCParameterSets(
            None,
            pointers.len(),
            NonNull::from(&pointers).cast(),
            NonNull::from(&sizes).cast(),
            LENGTH_PREFIX as i32,
            None,
            NonNull::from(&mut description),
        )
    };
    match NonNull::new(description.cast_mut()) {
        // SAFETY: the function returns a description the caller must release.
        Some(description) if status == 0 => Ok(unsafe { CFRetained::from_raw(description) }),
        _ => Err(OutputError::Failed(format!("HEVC parameter sets refused: error {status}"))),
    }
}

/// Copies the frame into a CoreMedia block: VideoToolbox may keep it after `decode_frame`.
fn sample_buffer(data: &[u8], format: &CMFormatDescription) -> Result<CFRetained<CMSampleBuffer>, OutputError> {
    let failed = |what: &str, status: i32| OutputError::Failed(format!("{what}: error {status}"));
    let mut block: *mut CMBlockBuffer = ptr::null_mut();
    // SAFETY: without a provided block, CoreMedia allocates `data.len()` bytes and writes the output pointer.
    let status = unsafe {
        CMBlockBuffer::create_with_memory_block(
            None,
            ptr::null_mut(),
            data.len(),
            None,
            ptr::null(),
            0,
            data.len(),
            kCMBlockBufferAssureMemoryNowFlag,
            NonNull::from(&mut block),
        )
    };
    let block = NonNull::new(block).filter(|_| status == 0).ok_or_else(|| failed("CoreMedia block", status))?;
    // SAFETY: block created above, to be released by the caller.
    let block = unsafe { CFRetained::from_raw(block) };
    // SAFETY: the block is exactly `data.len()` bytes.
    let status = unsafe { CMBlockBuffer::replace_data_bytes(NonNull::from(data).cast(), &block, 0, data.len()) };
    if status != 0 {
        return Err(failed("copy into CoreMedia block", status));
    }
    let sizes = [data.len()];
    let mut sample: *mut CMSampleBuffer = ptr::null_mut();
    // SAFETY: one sample without timing, one size; the buffer retains the block and the format.
    let status = unsafe {
        CMSampleBuffer::create_ready(
            None,
            Some(&block),
            Some(format),
            1,
            0,
            ptr::null(),
            1,
            sizes.as_ptr(),
            NonNull::from(&mut sample),
        )
    };
    let sample = NonNull::new(sample).filter(|_| status == 0).ok_or_else(|| failed("CoreMedia sample", status))?;
    // SAFETY: sample created above, to be released by the caller.
    Ok(unsafe { CFRetained::from_raw(sample) })
}

fn decoder_specification() -> CFRetained<CFDictionary<CFString, CFType>> {
    // SAFETY: VideoToolbox constant, valid for the whole run.
    let key = unsafe { kVTVideoDecoderSpecification_EnableHardwareAcceleratedVideoDecoder };
    CFDictionary::from_slices(&[key], &[CFBoolean::new(true) as &CFType])
}

/// Metal-compatible images, in IOSurface: the renderer reads them without a copy.
fn image_attributes(pixel_format: u32) -> CFRetained<CFDictionary<CFString, CFType>> {
    let surface = CFDictionary::<CFString, CFType>::empty();
    let pixel_format = CFNumber::new_i32(pixel_format as i32);
    // SAFETY: CoreVideo constants, valid for the whole run.
    let (format_key, metal_key, surface_key) = unsafe {
        (kCVPixelBufferPixelFormatTypeKey, kCVPixelBufferMetalCompatibilityKey, kCVPixelBufferIOSurfacePropertiesKey)
    };
    let mut keys = vec![metal_key, surface_key];
    let mut values: Vec<&CFType> = vec![CFBoolean::new(true), &surface];
    if pixel_format.as_i32() != Some(0) {
        keys.push(format_key);
        values.push(&pixel_format);
    }
    CFDictionary::from_slices(&keys, &values)
}

fn set_real_time(session: &VTDecompressionSession) {
    // SAFETY: documented boolean property of decompression sessions.
    let status =
        unsafe { VTSessionSetProperty(session, kVTDecompressionPropertyKey_RealTime, Some(CFBoolean::new(true))) };
    if status != 0 {
        log::debug!("Decoder real-time priority refused: error {status}");
    }
}
