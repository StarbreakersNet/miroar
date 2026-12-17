//! Rendu Metal : les plans Y et CbCr de l'image décodée, lus sans copie (CVMetalTextureCache),
//! convertis en RGB par un shader et présentés dans le CAMetalLayer de la fenêtre du flux.
//!
//! Le calque garde la résolution du flux (`drawableSize`) ; Core Animation le met à l'échelle de
//! la fenêtre en gardant les proportions. En SDR, l'image est celle du bureau Windows, en sRGB.
//! In HDR (see `HdrRendering`), the PQ signal is either handed to macOS untouched, like a native
//! HDR video, or decoded to linear BT.2020 where 1.0 is the host's SDR white. Either way the
//! host display's peak luminance guides macOS's tone mapping (EDR metadata).

use std::ffi::c_void;
use std::ptr::{self, NonNull};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use block2::RcBlock;
use miroar_protocol::video::SourceColor;
use miroar_protocol::video::{BitDepth, VideoFormat};
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::ProtocolObject;
use objc2_core_foundation::{CFRetained, CFString, CGSize};
use objc2_core_graphics::{
    CGColorSpace, kCGColorSpaceExtendedLinearITUR_2020, kCGColorSpaceITUR_2100_PQ, kCGColorSpaceSRGB,
};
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
    MTLCommandBuffer, MTLCommandEncoder, MTLCommandQueue, MTLCreateSystemDefaultDevice, MTLDevice, MTLLibrary,
    MTLLoadAction, MTLPixelFormat, MTLPrimitiveType, MTLRenderCommandEncoder, MTLRenderPassDescriptor,
    MTLRenderPipelineDescriptor, MTLRenderPipelineState, MTLStoreAction,
};
use objc2_quartz_core::{CAEDRMetadata, CAMetalDrawable, CAMetalLayer, kCAGravityResizeAspect};

use super::frame::{DecodedFrame, FrameSlot};
use crate::platform::{DEFAULT_HDR_PEAK_NITS, HdrRendering, OutputError};

const SHADER: &str = include_str!("ycbcr.metal");

/// Trois images en vol au plus : le décodeur n'attend jamais le rendu.
const DRAWABLE_COUNT: usize = 3;

pub type Device = Retained<ProtocolObject<dyn MTLDevice>>;

pub fn default_device() -> Result<Device, OutputError> {
    MTLCreateSystemDefaultDevice().ok_or_else(|| OutputError::Failed("no Metal GPU".to_owned()))
}

/// Blanc de référence du HDR (BT.2408), si le PC n'a pas donné le sien.
const DEFAULT_WHITE_NITS: f32 = 203.0;
const DEFAULT_BLACK_NITS: f32 = 0.005;
const PQ_PEAK_NITS: f32 = 10000.0;

/// Ce que le calque affiche : 10 bits sans HDR pour éviter les aplats en dégradé, lumière
/// linéaire en virgule flottante en HDR.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Output {
    pub width: u32,
    pub height: u32,
    pub is_hdr: bool,
    pub is_ten_bit: bool,
    /// Luminance qui devient le blanc du Mac (blanc SDR de Windows).
    pub white_nits: f32,
    pub peak_nits: f32,
    pub black_nits: f32,
    pub hdr_rendering: HdrRendering,
}

impl Output {
    pub fn of(format: &VideoFormat, color: Option<&SourceColor>, hdr_rendering: HdrRendering) -> Self {
        let known = |value: f32, default: f32| if value > 0.0 { value } else { default };
        let color = color.filter(|color| color.is_hdr_display);
        Self {
            width: format.resolution.width,
            height: format.resolution.height,
            is_hdr: format.hdr,
            is_ten_bit: format.bit_depth == BitDepth::Ten,
            white_nits: known(color.map_or(0.0, |color| f32::from(color.sdr_white_nits)), DEFAULT_WHITE_NITS),
            peak_nits: known(
                color.map_or(0.0, |color| f32::from(color.max_luminance_nits)),
                f32::from(DEFAULT_HDR_PEAK_NITS),
            ),
            black_nits: known(
                color.map_or(0.0, |color| color.min_luminance_millinits as f32 / 1000.0),
                DEFAULT_BLACK_NITS,
            ),
            hdr_rendering,
        }
    }

    fn is_desktop_white(self) -> bool {
        self.is_hdr && self.hdr_rendering == HdrRendering::DesktopWhite
    }

    /// Scale from decoded PQ (1.0 = 10,000 nits) to the client's white; 0 keeps the PQ signal as is.
    fn pq_scale(self) -> f32 {
        if self.is_desktop_white() { PQ_PEAK_NITS / self.white_nits } else { 0.0 }
    }

    /// The layer's color space: PQ handed over untouched, as a native HDR video player does,
    /// or linear light where 1.0 is the host's SDR white.
    fn color_space(self) -> &'static CFString {
        // SAFETY: Core Graphics constants, valid for the whole run.
        unsafe {
            match (self.is_hdr, self.hdr_rendering) {
                (false, _) => kCGColorSpaceSRGB,
                (true, HdrRendering::Native) => kCGColorSpaceITUR_2100_PQ,
                (true, HdrRendering::DesktopWhite) => kCGColorSpaceExtendedLinearITUR_2020,
            }
        }
    }

    /// Nits that an EDR value of 1.0 stands for: 10,000 for a normalized PQ signal (Apple's rule).
    fn optical_output_scale(self) -> f32 {
        if self.is_desktop_white() { self.white_nits } else { PQ_PEAK_NITS }
    }

    fn pixel_format(self) -> MTLPixelFormat {
        match (self.is_hdr, self.is_ten_bit) {
            (true, _) => MTLPixelFormat::RGBA16Float,
            (false, true) => MTLPixelFormat::BGR10A2Unorm,
            (false, false) => MTLPixelFormat::BGRA8Unorm,
        }
    }
}

/// Prépare le calque de la fenêtre ; appelé sur le thread principal, avant le premier rendu.
pub fn configure_layer(layer: &CAMetalLayer, device: &Device, output: Output) {
    layer.setDevice(Some(device));
    layer.setPixelFormat(output.pixel_format());
    layer.setFramebufferOnly(true);
    layer.setDrawableSize(CGSize { width: f64::from(output.width), height: f64::from(output.height) });
    layer.setMaximumDrawableCount(DRAWABLE_COUNT);
    layer.setDisplaySyncEnabled(true);
    layer.setAllowsNextDrawableTimeout(true);
    // SAFETY: constante de Core Animation, valide pendant toute l'exécution.
    layer.setContentsGravity(unsafe { kCAGravityResizeAspect });
    layer.setColorspace(CGColorSpace::with_name(Some(output.color_space())).as_deref());
    layer.setWantsExtendedDynamicRangeContent(output.is_hdr);
    if output.is_hdr && CAEDRMetadata::isAvailable() {
        let metadata = CAEDRMetadata::HDR10MetadataWithMinLuminance_maxLuminance_opticalOutputScale(
            output.black_nits,
            output.peak_nits,
            output.optical_output_scale(),
        );
        layer.setEDRMetadata(Some(&metadata));
    }
}

pub struct Renderer {
    layer: Retained<CAMetalLayer>,
    queue: Retained<ProtocolObject<dyn MTLCommandQueue>>,
    pipeline: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
    cache: CFRetained<CVMetalTextureCache>,
    is_hdr: bool,
    pq_scale: f32,
    presented: Arc<AtomicU64>,
}

// SAFETY: les objets Metal sont utilisables depuis n'importe quel thread, et `nextDrawable` aussi ;
// le calque a été configuré sur le thread principal avant que le rendu ne démarre, et le
// rendu ne touche plus à ses propriétés.
unsafe impl Send for Renderer {}

impl Renderer {
    /// `presented` compte les images confiées à l'écran.
    pub fn new(
        device: &Device,
        layer: Retained<CAMetalLayer>,
        output: Output,
        presented: Arc<AtomicU64>,
    ) -> Result<Self, OutputError> {
        let failed = |what: &str| OutputError::Failed(format!("Metal : {what}"));
        let queue = device.newCommandQueue().ok_or_else(|| failed("command queue"))?;
        let pipeline = pipeline(device, output.pixel_format())?;
        let mut cache: *mut CVMetalTextureCache = ptr::null_mut();
        // SAFETY: `device` est valide ; le cache créé est rendu à l'appelant.
        let status = unsafe { CVMetalTextureCache::create(None, None, device, None, NonNull::from(&mut cache)) };
        let cache = NonNull::new(cache).filter(|_| status == 0).ok_or_else(|| failed("texture cache"))?;
        // SAFETY: cache créé ci-dessus, à libérer par l'appelant.
        let cache = unsafe { CFRetained::from_raw(cache) };
        Ok(Self { layer, queue, pipeline, cache, is_hdr: output.is_hdr, pq_scale: output.pq_scale(), presented })
    }

    /// Rend chaque image dès qu'elle arrive, jusqu'à l'arrêt du flux.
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
        let conversion = planes.conversion(self.is_hdr, self.pq_scale);
        let Some(command) = self.encode(&drawable, &luma, &chroma, &conversion) else {
            return;
        };
        let keep_alive = (luma, chroma, frame);
        let completed = RcBlock::new(move |_: NonNull<ProtocolObject<dyn MTLCommandBuffer>>| {
            let _ = &keep_alive;
        });
        // SAFETY: Metal retient le bloc jusqu'à son appel ; les textures restent ainsi valides
        // tant que le GPU les lit.
        unsafe { command.addCompletedHandler(RcBlock::as_ptr(&completed)) };
        command.presentDrawable(ProtocolObject::from_ref(&*drawable));
        command.commit();
        self.presented.fetch_add(1, Ordering::Relaxed);
        self.cache.flush(0);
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
        // SAFETY: l'attachement 0 existe toujours.
        let attachment = unsafe { pass.colorAttachments().objectAtIndexedSubscript(0) };
        attachment.setTexture(Some(&drawable.texture()));
        attachment.setLoadAction(MTLLoadAction::DontCare);
        attachment.setStoreAction(MTLStoreAction::Store);
        let encoder = command.renderCommandEncoderWithDescriptor(&pass)?;
        encoder.setRenderPipelineState(&self.pipeline);
        // SAFETY: indices et taille conformes à `ycbcr.metal` ; Metal copie les octets de `conversion`.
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
        // SAFETY: l'image est une IOSurface compatible Metal (demandée au décodeur), le plan existe.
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
        // SAFETY: texture créée ci-dessus, à libérer par l'appelant.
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
    // SAFETY: l'attachement 0 existe toujours.
    unsafe { descriptor.colorAttachments().objectAtIndexedSubscript(0) }.setPixelFormat(pixel_format);
    device
        .newRenderPipelineStateWithDescriptor_error(&descriptor)
        .map_err(|error| failed(&format!("pipeline: {error}")))
}

/// Matrice YCbCr → R'G'B' (en colonnes), décalage et échelle du PQ, au format de `Conversion` dans `ycbcr.metal`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
struct Conversion {
    matrix: [[f32; 4]; 3],
    offset: [f32; 4],
    pq_scale: f32,
    padding: [f32; 3],
}

/// Formats biplanaires que le rendu sait lire : (format CoreVideo, 10 bits, plage complète).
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

/// Plans d'une image biplanaire : textures et plages de valeurs.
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

    /// BT.709 en SDR, BT.2020 en HDR. En 10 bits, CoreVideo range les valeurs dans les bits de
    /// poids fort de 16 bits : une unité vaut 64 / 65535 une fois lue en `unorm`.
    fn conversion(self, is_hdr: bool, pq_scale: f32) -> Conversion {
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
        let (kr, kb) = if is_hdr { (0.2627, 0.0593) } else { (0.2126, 0.0722) };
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
            pq_scale,
            padding: [0.0; 3],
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
        let conversion = planes.conversion(false, 0.0);
        assert!(close(apply(&conversion, [16.0 / 255.0, 128.0 / 255.0, 128.0 / 255.0]), [0.0; 3]));
        assert!(close(apply(&conversion, [235.0 / 255.0, 128.0 / 255.0, 128.0 / 255.0]), [1.0; 3]));
    }

    #[test]
    fn video_range_10_bit_white_and_red() {
        let planes = Planes::of(kCVPixelFormatType_444YpCbCr10BiPlanarVideoRange).unwrap();
        assert_eq!(planes.luma_format, MTLPixelFormat::R16Unorm);
        let conversion = planes.conversion(false, 0.0);
        let unorm = |value: f32| value * 64.0 / 65535.0;
        assert!(close(apply(&conversion, [unorm(940.0), unorm(512.0), unorm(512.0)]), [1.0; 3]));
        // Rouge pur BT.709 en 10 bits, plage limitée : Y 250, Cb 409, Cr 960.
        let red = apply(&conversion, [unorm(250.0), unorm(409.0), unorm(960.0)]);
        assert!(close(red, [1.0, 0.0, 0.0]), "{red:?}");
    }

    #[test]
    fn hdr_maps_the_windows_sdr_white_to_one() {
        let format = VideoFormat { hdr: true, ..VideoFormat::default() };
        let color = SourceColor {
            is_hdr_display: true,
            is_hdr_capture: true,
            sdr_white_nits: 250,
            max_luminance_nits: 0,
            max_full_frame_nits: 0,
            min_luminance_millinits: 0,
        };
        let output = Output::of(&format, Some(&color), HdrRendering::DesktopWhite);
        assert_eq!((output.white_nits, output.peak_nits), (250.0, f32::from(DEFAULT_HDR_PEAK_NITS)));
        assert_eq!((output.pq_scale(), output.optical_output_scale()), (40.0, 250.0));
        assert_eq!(Output::of(&VideoFormat::default(), Some(&color), HdrRendering::DesktopWhite).pq_scale(), 0.0);
    }

    #[test]
    fn native_hdr_keeps_the_pq_signal() {
        let format = VideoFormat { hdr: true, ..VideoFormat::default() };
        let output = Output::of(&format, None, HdrRendering::Native);
        assert_eq!((output.pq_scale(), output.optical_output_scale()), (0.0, PQ_PEAK_NITS));
    }

    #[test]
    fn full_range_8_bit_white() {
        let planes = Planes::of(kCVPixelFormatType_444YpCbCr8BiPlanarFullRange).unwrap();
        let conversion = planes.conversion(false, 0.0);
        assert!(close(apply(&conversion, [1.0, 128.0 / 255.0, 128.0 / 255.0]), [1.0; 3]));
    }
}
