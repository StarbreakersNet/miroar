//! Metal rendering: the Y and CbCr planes of the decoded frame, read without a copy (CVMetalTextureCache),
//! converted to RGB by a shader and presented in the stream window's CAMetalLayer.
//!
//! The layer keeps the stream's resolution (`drawableSize`); Core Animation scales it to the
//! layer's frame, which the window places according to the scaling mode. In SDR, the image is the Windows desktop
//! or a capture box's picture, in sRGB.
//! In HDR, the PQ signal is handed to macOS untouched, with HDR10 metadata: without it, macOS
//! reads PQ relative to SDR white (100 nits = EDR 1.0), so the image gets brighter with the
//! client's brightness and clips early. With it, each level keeps its nits, as in a native player,
//! and the announced peak (`WindowOptions::hdr_peak_nits`) drives macOS's tone mapping.

use std::ffi::c_void;
use std::ptr::{self, NonNull};
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};

use block2::RcBlock;
use miroar_protocol::now_us;
use miroar_protocol::video::{BitDepth, VideoFormat};
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::ProtocolObject;
use objc2_core_foundation::{CFRetained, CGSize};
use objc2_core_graphics::{CGColorSpace, kCGColorSpaceITUR_2100_PQ, kCGColorSpaceSRGB};
use objc2_core_video::{
    CVImageBuffer, CVMetalTexture, CVMetalTextureCache, CVMetalTextureGetTexture, CVPixelBufferGetHeightOfPlane,
    CVPixelBufferGetPixelFormatType, CVPixelBufferGetWidthOfPlane, kCVPixelFormatType_420YpCbCr8BiPlanarFullRange,
    kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange, kCVPixelFormatType_420YpCbCr10BiPlanarFullRange,
    kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange, kCVPixelFormatType_444YpCbCr8BiPlanarFullRange,
    kCVPixelFormatType_444YpCbCr8BiPlanarVideoRange, kCVPixelFormatType_444YpCbCr10BiPlanarFullRange,
    kCVPixelFormatType_444YpCbCr10BiPlanarVideoRange,
};
use objc2_foundation::NSString;
use objc2_metal::{
    MTLCommandBuffer, MTLCommandEncoder, MTLCommandQueue, MTLCreateSystemDefaultDevice, MTLDevice, MTLDrawable,
    MTLLibrary, MTLLoadAction, MTLPixelFormat, MTLPrimitiveType, MTLRenderCommandEncoder, MTLRenderPassDescriptor,
    MTLRenderPipelineDescriptor, MTLRenderPipelineState, MTLStoreAction,
};
use objc2_quartz_core::{CACurrentMediaTime, CAEDRMetadata, CAMetalDrawable, CAMetalLayer, kCAGravityResize};

use super::frame::{DecodedFrame, FrameSlot, Matrix};
use crate::platform::{FrameTimes, OutputError};

const SHADER: &str = include_str!("ycbcr.metal");

/// At most three frames in flight: the decoder never waits for rendering.
const DRAWABLE_COUNT: usize = 3;

pub type Device = Retained<ProtocolObject<dyn MTLDevice>>;

pub fn default_device() -> Result<Device, OutputError> {
    MTLCreateSystemDefaultDevice().ok_or_else(|| OutputError::Failed("no Metal GPU".to_owned()))
}

const MASTERING_BLACK_NITS: f32 = 0.005;
/// Apple's rule for a normalized PQ signal: 1.0 stands for 10,000 nits.
const PQ_PEAK_NITS: f32 = 10000.0;

/// What the layer shows: 10 bits without HDR to avoid banding in gradients, PQ in HDR.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Output {
    pub width: u32,
    pub height: u32,
    pub is_hdr: bool,
    pub is_ten_bit: bool,
    pub peak_nits: f32,
}

impl Output {
    pub fn of(format: &VideoFormat, peak_nits: u16) -> Self {
        Self {
            width: format.resolution.width,
            height: format.resolution.height,
            is_hdr: format.hdr,
            is_ten_bit: format.bit_depth == BitDepth::Ten,
            peak_nits: f32::from(peak_nits),
        }
    }

    fn pixel_format(self) -> MTLPixelFormat {
        match (self.is_hdr, self.is_ten_bit) {
            (true, _) => MTLPixelFormat::RGBA16Float,
            (false, true) => MTLPixelFormat::BGR10A2Unorm,
            (false, false) => MTLPixelFormat::BGRA8Unorm,
        }
    }
}

/// Prepares the window's layer; called on the main thread, before the first render.
pub fn configure_layer(layer: &CAMetalLayer, device: &Device, output: Output) {
    layer.setDevice(Some(device));
    layer.setPixelFormat(output.pixel_format());
    layer.setFramebufferOnly(true);
    layer.setDrawableSize(CGSize { width: f64::from(output.width), height: f64::from(output.height) });
    layer.setMaximumDrawableCount(DRAWABLE_COUNT);
    layer.setDisplaySyncEnabled(true);
    layer.setAllowsNextDrawableTimeout(true);
    // SAFETY: Core Animation constant, valid for the whole run.
    layer.setContentsGravity(unsafe { kCAGravityResize });
    // SAFETY: Core Graphics constants, valid for the whole run.
    let space_name = unsafe { if output.is_hdr { kCGColorSpaceITUR_2100_PQ } else { kCGColorSpaceSRGB } };
    layer.setColorspace(CGColorSpace::with_name(Some(space_name)).as_deref());
    layer.setWantsExtendedDynamicRangeContent(output.is_hdr);
    if output.is_hdr && CAEDRMetadata::isAvailable() {
        let metadata = CAEDRMetadata::HDR10MetadataWithMinLuminance_maxLuminance_opticalOutputScale(
            MASTERING_BLACK_NITS,
            output.peak_nits,
            PQ_PEAK_NITS,
        );
        layer.setEDRMetadata(Some(&metadata));
    }
}

/// When frames reached the client's screen, summed until the statistics read them.
#[derive(Default)]
pub struct ScreenTimes {
    display_us: AtomicU64,
    displayed: AtomicU64,
    total_us: AtomicI64,
    totals: AtomicU64,
}

impl ScreenTimes {
    fn record(&self, times: FrameTimes, decoded_us: u64, on_screen_us: u64) {
        self.display_us.fetch_add(on_screen_us.saturating_sub(decoded_us), Ordering::Relaxed);
        self.displayed.fetch_add(1, Ordering::Relaxed);
        if let Some(shown_us) = times.host_shown_us {
            self.total_us.fetch_add(on_screen_us as i64 - shown_us as i64, Ordering::Relaxed);
            self.totals.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Averages since the last call: from decoded to on screen, then from shown on the host to on screen.
    pub fn take(&self) -> (Option<f64>, Option<f64>) {
        let displayed = self.displayed.swap(0, Ordering::AcqRel);
        let display_us = self.display_us.swap(0, Ordering::AcqRel);
        let totals = self.totals.swap(0, Ordering::AcqRel);
        let total_us = self.total_us.swap(0, Ordering::AcqRel);
        (
            (displayed > 0).then(|| display_us as f64 / displayed as f64 / 1000.0),
            (totals > 0).then(|| total_us as f64 / totals as f64 / 1000.0),
        )
    }
}

pub struct Renderer {
    layer: Retained<CAMetalLayer>,
    queue: Retained<ProtocolObject<dyn MTLCommandQueue>>,
    pipeline: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
    cache: CFRetained<CVMetalTextureCache>,
    default_matrix: Matrix,
    presented: Arc<AtomicU64>,
    screen_times: Arc<ScreenTimes>,
}

// SAFETY: Metal objects can be used from any thread, and `nextDrawable` too;
// the layer was configured on the main thread before rendering started, and
// rendering no longer touches its properties.
unsafe impl Send for Renderer {}

impl Renderer {
    /// `presented` counts the frames handed to the display, `screen_times` times those it showed.
    pub fn new(
        device: &Device,
        layer: Retained<CAMetalLayer>,
        output: Output,
        presented: Arc<AtomicU64>,
        screen_times: Arc<ScreenTimes>,
    ) -> Result<Self, OutputError> {
        let failed = |what: &str| OutputError::Failed(format!("Metal : {what}"));
        let queue = device.newCommandQueue().ok_or_else(|| failed("command queue"))?;
        let pipeline = pipeline(device, output.pixel_format())?;
        let mut cache: *mut CVMetalTextureCache = ptr::null_mut();
        // SAFETY: `device` is valid; the created cache is returned to the caller.
        let status = unsafe { CVMetalTextureCache::create(None, None, device, None, NonNull::from(&mut cache)) };
        let cache = NonNull::new(cache).filter(|_| status == 0).ok_or_else(|| failed("texture cache"))?;
        // SAFETY: cache created above, to be released by the caller.
        let cache = unsafe { CFRetained::from_raw(cache) };
        let default_matrix = if output.is_hdr { Matrix::Bt2020 } else { Matrix::Bt709 };
        Ok(Self { layer, queue, pipeline, cache, default_matrix, presented, screen_times })
    }

    /// Renders each frame as soon as it arrives, until the stream stops.
    pub fn run(self, slot: &FrameSlot) {
        while let Some(frame) = slot.wait() {
            autoreleasepool(|_| self.draw(frame));
        }
    }

    fn draw(&self, frame: DecodedFrame) {
        let image = frame.image();
        let Some(planes) = Planes::of(CVPixelBufferGetPixelFormatType(image)) else {
            log::warn!("Unexpected pixel format: {:#x}", CVPixelBufferGetPixelFormatType(image));
            return;
        };
        let (Some(luma), Some(chroma)) =
            (self.plane(image, 0, planes.luma_format), self.plane(image, 1, planes.chroma_format))
        else {
            return;
        };
        let Some(drawable) = self.layer.nextDrawable() else {
            return;
        };
        let conversion = planes.conversion(frame.matrix.unwrap_or(self.default_matrix));
        let Some(command) = self.encode(&drawable, &luma, &chroma, &conversion) else {
            return;
        };
        self.time_on_screen(&drawable, &frame);
        let keep_alive = (luma, chroma, frame);
        let completed = RcBlock::new(move |_: NonNull<ProtocolObject<dyn MTLCommandBuffer>>| {
            let _ = &keep_alive;
        });
        // SAFETY: Metal retains the block until it is called; the textures thus stay valid
        // while the GPU reads them.
        unsafe { command.addCompletedHandler(RcBlock::as_ptr(&completed)) };
        command.presentDrawable(ProtocolObject::from_ref(&*drawable));
        command.commit();
        self.presented.fetch_add(1, Ordering::Relaxed);
        self.cache.flush(0);
    }

    fn time_on_screen(&self, drawable: &ProtocolObject<dyn CAMetalDrawable>, frame: &DecodedFrame) {
        let (screen_times, times, decoded_us) = (self.screen_times.clone(), frame.times, frame.decoded_us);
        let presented = RcBlock::new(move |drawable: NonNull<ProtocolObject<dyn MTLDrawable>>| {
            // SAFETY: Metal passes the drawable it presented, valid during the call.
            let presented_time = unsafe { drawable.as_ref() }.presentedTime();
            if presented_time > 0.0 {
                let ago_us = ((CACurrentMediaTime() - presented_time) * 1_000_000.0).max(0.0) as u64;
                screen_times.record(times, decoded_us, now_us().saturating_sub(ago_us));
            }
        });
        // SAFETY: Metal retains the block until the drawable is presented or dropped.
        unsafe { drawable.addPresentedHandler(RcBlock::as_ptr(&presented)) };
    }

    fn encode(
        &self,
        drawable: &ProtocolObject<dyn CAMetalDrawable>,
        luma: &CFRetained<CVMetalTexture>,
        chroma: &CFRetained<CVMetalTexture>,
        conversion: &Conversion,
    ) -> Option<Retained<ProtocolObject<dyn MTLCommandBuffer>>> {
        let luma = CVMetalTextureGetTexture(luma)?;
        let chroma = CVMetalTextureGetTexture(chroma)?;
        let command = self.queue.commandBuffer()?;
        let pass = MTLRenderPassDescriptor::new();
        // SAFETY: attachment 0 always exists.
        let attachment = unsafe { pass.colorAttachments().objectAtIndexedSubscript(0) };
        attachment.setTexture(Some(&drawable.texture()));
        attachment.setLoadAction(MTLLoadAction::DontCare);
        attachment.setStoreAction(MTLStoreAction::Store);
        let encoder = command.renderCommandEncoderWithDescriptor(&pass)?;
        encoder.setRenderPipelineState(&self.pipeline);
        // SAFETY: indices and size match `ycbcr.metal`; Metal copies the bytes of `conversion`.
        unsafe {
            encoder.setFragmentTexture_atIndex(Some(&luma), 0);
            encoder.setFragmentTexture_atIndex(Some(&chroma), 1);
            encoder.setFragmentBytes_length_atIndex(
                NonNull::from(conversion).cast::<c_void>(),
                size_of::<Conversion>(),
                0,
            );
            encoder.drawPrimitives_vertexStart_vertexCount(MTLPrimitiveType::Triangle, 0, 3);
        }
        encoder.endEncoding();
        Some(command)
    }

    fn plane(&self, image: &CVImageBuffer, index: usize, format: MTLPixelFormat) -> Option<CFRetained<CVMetalTexture>> {
        let width = CVPixelBufferGetWidthOfPlane(image, index);
        let height = CVPixelBufferGetHeightOfPlane(image, index);
        let mut texture: *mut CVMetalTexture = ptr::null_mut();
        // SAFETY: the image is a Metal-compatible IOSurface (requested from the decoder), the plane exists.
        let status = unsafe {
            CVMetalTextureCache::create_texture_from_image(
                None,
                &self.cache,
                image,
                None,
                format,
                width,
                height,
                index,
                NonNull::from(&mut texture),
            )
        };
        let texture = NonNull::new(texture).filter(|_| status == 0)?;
        // SAFETY: texture created above, to be released by the caller.
        Some(unsafe { CFRetained::from_raw(texture) })
    }
}

fn pipeline(
    device: &Device,
    pixel_format: MTLPixelFormat,
) -> Result<Retained<ProtocolObject<dyn MTLRenderPipelineState>>, OutputError> {
    let failed = |what: &str| OutputError::Failed(format!("Metal : {what}"));
    let library = device
        .newLibraryWithSource_options_error(&NSString::from_str(SHADER), None)
        .map_err(|error| failed(&format!("shader: {error}")))?;
    let vertex =
        library.newFunctionWithName(&NSString::from_str("fullscreen_vertex")).ok_or_else(|| failed("vertex"))?;
    let fragment =
        library.newFunctionWithName(&NSString::from_str("ycbcr_fragment")).ok_or_else(|| failed("fragment"))?;
    let descriptor = MTLRenderPipelineDescriptor::new();
    descriptor.setVertexFunction(Some(&vertex));
    descriptor.setFragmentFunction(Some(&fragment));
    // SAFETY: attachment 0 always exists.
    unsafe { descriptor.colorAttachments().objectAtIndexedSubscript(0) }.setPixelFormat(pixel_format);
    device
        .newRenderPipelineStateWithDescriptor_error(&descriptor)
        .map_err(|error| failed(&format!("pipeline: {error}")))
}

/// YCbCr → R'G'B' matrix (by columns) and offset, in the layout of `Conversion` in `ycbcr.metal`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
struct Conversion {
    matrix: [[f32; 4]; 3],
    offset: [f32; 4],
}

/// Biplanar formats the renderer can read: (CoreVideo format, 10-bit, full range).
const BIPLANAR_FORMATS: [(u32, bool, bool); 8] = [
    (kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange, false, false),
    (kCVPixelFormatType_444YpCbCr8BiPlanarVideoRange, false, false),
    (kCVPixelFormatType_420YpCbCr8BiPlanarFullRange, false, true),
    (kCVPixelFormatType_444YpCbCr8BiPlanarFullRange, false, true),
    (kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange, true, false),
    (kCVPixelFormatType_444YpCbCr10BiPlanarVideoRange, true, false),
    (kCVPixelFormatType_420YpCbCr10BiPlanarFullRange, true, true),
    (kCVPixelFormatType_444YpCbCr10BiPlanarFullRange, true, true),
];

/// Planes of a biplanar image: textures and value ranges.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Planes {
    luma_format: MTLPixelFormat,
    chroma_format: MTLPixelFormat,
    is_ten_bit: bool,
    is_full_range: bool,
}

impl Planes {
    fn of(pixel_format: u32) -> Option<Self> {
        let (_, is_ten_bit, is_full_range) =
            BIPLANAR_FORMATS.iter().copied().find(|&(format, _, _)| format == pixel_format)?;
        let (luma_format, chroma_format) = if is_ten_bit {
            (MTLPixelFormat::R16Unorm, MTLPixelFormat::RG16Unorm)
        } else {
            (MTLPixelFormat::R8Unorm, MTLPixelFormat::RG8Unorm)
        };
        Some(Self { luma_format, chroma_format, is_ten_bit, is_full_range })
    }

    /// At 10-bit, CoreVideo stores values in the most significant
    /// bits of 16: one unit is 64 / 65535 once read as `unorm`.
    fn conversion(self, matrix: Matrix) -> Conversion {
        let (unit, levels, max_code) =
            if self.is_ten_bit { (64.0 / 65535.0, 4.0, 1023.0) } else { (1.0 / 255.0, 1.0, 255.0) };
        let (luma_black, luma_span, chroma_span) = if self.is_full_range {
            (0.0, max_code, max_code)
        } else {
            (16.0 * levels, 219.0 * levels, 224.0 * levels)
        };
        let luma_scale = 1.0 / (luma_span * unit);
        let chroma_scale = 1.0 / (chroma_span * unit);
        let chroma_middle = (128.0 * levels * unit) as f32;
        let (kr, kb) = match matrix {
            Matrix::Bt601 => (0.299, 0.114),
            Matrix::Bt709 => (0.2126, 0.0722),
            Matrix::Bt2020 => (0.2627, 0.0593),
        };
        let kg = 1.0 - kr - kb;
        let r_cr = 2.0 * (1.0 - kr);
        let b_cb = 2.0 * (1.0 - kb);
        let g_cb = 2.0 * kb * (1.0 - kb) / kg;
        let g_cr = 2.0 * kr * (1.0 - kr) / kg;
        let y = luma_scale as f32;
        Conversion {
            matrix: [
                [y, y, y, 0.0],
                [0.0, (-g_cb * chroma_scale) as f32, (b_cb * chroma_scale) as f32, 0.0],
                [(r_cr * chroma_scale) as f32, (-g_cr * chroma_scale) as f32, 0.0, 0.0],
            ],
            offset: [(luma_black * unit) as f32, chroma_middle, chroma_middle, 0.0],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(conversion: &Conversion, ycbcr: [f32; 3]) -> [f32; 3] {
        let centered = [0, 1, 2].map(|i| ycbcr[i] - conversion.offset[i]);
        [0, 1, 2].map(|row| (0..3).map(|col| conversion.matrix[col][row] * centered[col]).sum())
    }

    fn close(a: [f32; 3], b: [f32; 3]) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.002)
    }

    #[test]
    fn video_range_8_bit_black_and_white() {
        let planes = Planes::of(kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange).unwrap();
        let conversion = planes.conversion(Matrix::Bt709);
        assert!(close(apply(&conversion, [16.0 / 255.0, 128.0 / 255.0, 128.0 / 255.0]), [0.0; 3]));
        assert!(close(apply(&conversion, [235.0 / 255.0, 128.0 / 255.0, 128.0 / 255.0]), [1.0; 3]));
    }

    #[test]
    fn video_range_10_bit_white_and_red() {
        let planes = Planes::of(kCVPixelFormatType_444YpCbCr10BiPlanarVideoRange).unwrap();
        assert_eq!(planes.luma_format, MTLPixelFormat::R16Unorm);
        let conversion = planes.conversion(Matrix::Bt709);
        let unorm = |value: f32| value * 64.0 / 65535.0;
        assert!(close(apply(&conversion, [unorm(940.0), unorm(512.0), unorm(512.0)]), [1.0; 3]));
        // Pure BT.709 red in 10-bit, limited range: Y 250, Cb 409, Cr 960.
        let red = apply(&conversion, [unorm(250.0), unorm(409.0), unorm(960.0)]);
        assert!(close(red, [1.0, 0.0, 0.0]), "{red:?}");
    }

    #[test]
    fn full_range_8_bit_white() {
        let planes = Planes::of(kCVPixelFormatType_444YpCbCr8BiPlanarFullRange).unwrap();
        let conversion = planes.conversion(Matrix::Bt709);
        assert!(close(apply(&conversion, [1.0, 128.0 / 255.0, 128.0 / 255.0]), [1.0; 3]));
    }
    #[test]
    fn video_range_8_bit_bt601_red() {
        let planes = Planes::of(kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange).unwrap();
        let conversion = planes.conversion(Matrix::Bt601);
        // Pure red in BT.601, 8-bit limited range: Y 81, Cb 90, Cr 240.
        let red = apply(&conversion, [81.0 / 255.0, 90.0 / 255.0, 240.0 / 255.0]);
        assert!(red.iter().zip([1.0, 0.0, 0.0]).all(|(x, y)| (x - y).abs() < 0.01), "{red:?}");
    }
}
