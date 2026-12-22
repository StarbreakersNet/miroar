//! Draws the host's windows alone, over nothing, while its desktop is hidden. What [`Curtain`] says of a
//! frame becomes rectangles, each showing its part of the picture: the windows' shadows first, then the
//! windows, then the pointer if it is between them.

use std::ffi::c_void;
use std::ptr::NonNull;

use miroar_protocol::layout::{Area, CursorMask, HostWindow};
use miroar_protocol::video::Resolution;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_foundation::NSString;
use objc2_metal::{
    MTLBlendFactor, MTLBlendOperation, MTLDevice, MTLLibrary, MTLOrigin, MTLPixelFormat, MTLPrimitiveType, MTLRegion,
    MTLRenderCommandEncoder, MTLRenderPipelineDescriptor, MTLRenderPipelineState, MTLSize, MTLTexture,
    MTLTextureDescriptor,
};

use super::render::{Device, library};
use crate::curtain::Scene;
use crate::platform::OutputError;

const SHADER: &str = concat!(include_str!("ycbcr.metal"), include_str!("host_windows.metal"));
/// Metal takes at most 4 KB of values directly in a command.
const SHAPES_PER_DRAW: usize = 4096 / size_of::<Shape>();
/// As far as the shadow goes, in stream pixels.
const SHADOW_MARGIN: f32 = 36.0;

type Encoder = ProtocolObject<dyn MTLRenderCommandEncoder>;
type Pipeline = Retained<ProtocolObject<dyn MTLRenderPipelineState>>;
type Texture = Retained<ProtocolObject<dyn MTLTexture>>;

/// `Shape` in `host_windows.metal`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
struct Shape {
    origin: [f32; 2],
    size: [f32; 2],
    radius: f32,
    opacity: f32,
    margin: f32,
    padding: f32,
}

impl Shape {
    fn new(area: &Area, spread: f32) -> Self {
        Self {
            origin: [f32::from(area.x) - spread, f32::from(area.y) - spread],
            size: [f32::from(area.width) + 2.0 * spread, f32::from(area.height) + 2.0 * spread],
            radius: 0.0,
            opacity: 1.0,
            margin: 0.0,
            padding: 0.0,
        }
    }

    fn window(window: &HostWindow, spread: f32) -> Self {
        Self { radius: f32::from(window.radius), ..Self::new(&window.area, spread) }
    }
}

struct Cursor {
    mask: CursorMask,
    texture: Texture,
}

/// The shapes of the frame to draw, and what draws them.
pub struct HostWindows {
    device: Device,
    format: MTLPixelFormat,
    stream_size: [f32; 2],
    has_shadows: bool,
    window: Pipeline,
    shadow: Pipeline,
    cursor: Pipeline,
    /// In the order they are drawn, shadows apart. Both lists are reused from one frame to the next.
    windows: Vec<Shape>,
    shadows: Vec<Shape>,
    cursor_shape: Option<Shape>,
    last_cursor: Option<Cursor>,
}

impl HostWindows {
    /// `format`: of the see-through layer, the only one they can be drawn in.
    pub fn new(
        device: &Device,
        format: MTLPixelFormat,
        stream_size: Resolution,
        has_shadows: bool,
    ) -> Result<Self, OutputError> {
        let library = library(device, SHADER)?;
        let pipeline = |fragment: &str, operation| pipeline(device, &library, fragment, format, operation);
        Ok(Self {
            device: device.clone(),
            format,
            stream_size: [stream_size.width as f32, stream_size.height as f32],
            has_shadows,
            window: pipeline("window_fragment", MTLBlendOperation::Add)?,
            // Two shadows over each other are no darker than one.
            shadow: pipeline("shadow_fragment", MTLBlendOperation::Max)?,
            cursor: pipeline("cursor_fragment", MTLBlendOperation::Add)?,
            windows: Vec::new(),
            shadows: Vec::new(),
            cursor_shape: None,
            last_cursor: None,
        })
    }

    /// The layer may not be see-through yet when the first windows arrive.
    pub fn can_draw_in(&self, format: MTLPixelFormat) -> bool {
        format == self.format
    }

    pub fn prepare(&mut self, scene: &Scene) {
        self.windows.clear();
        self.shadows.clear();
        if scene.veil > 0.0 {
            let whole = Shape::new(&Area { x: 0, y: 0, width: 0, height: 0 }, 0.0);
            self.windows.push(Shape { size: self.stream_size, opacity: scene.veil, ..whole });
        }
        let windows = &scene.layout.windows;
        self.windows.extend(windows.iter().map(|window| Shape::window(window, scene.spread)));
        if self.has_shadows && scene.shadow > 0.0 {
            // A square window is maximized, snapped or the taskbar: it stops at an edge.
            let floating = windows.iter().filter(|window| window.radius > 0);
            self.shadows.extend(floating.map(|window| Shape {
                opacity: scene.shadow,
                margin: SHADOW_MARGIN,
                ..Shape::window(window, scene.spread)
            }));
        }
        self.cursor_shape = scene.layout.cursor.as_ref().and_then(|cursor| {
            if self.last_cursor.as_ref().is_none_or(|last| last.mask != cursor.mask) {
                self.last_cursor = mask_texture(&self.device, &cursor.mask)
                    .map(|texture| Cursor { mask: cursor.mask.clone(), texture });
            }
            self.last_cursor.is_some().then(|| Shape::new(&cursor.area, 0.0))
        });
    }

    /// The picture's planes and their conversion are already bound to the fragments.
    pub fn draw(&self, encoder: &Encoder) {
        // SAFETY: index 1 of both stages is `stream_size` in `host_windows.metal`, two floats that Metal copies.
        unsafe {
            let size = NonNull::from(&self.stream_size).cast::<c_void>();
            encoder.setVertexBytes_length_atIndex(size, size_of_val(&self.stream_size), 1);
            encoder.setFragmentBytes_length_atIndex(size, size_of_val(&self.stream_size), 1);
        }
        draw_shapes(encoder, &self.shadow, &self.shadows);
        draw_shapes(encoder, &self.window, &self.windows);
        if let (Some(shape), Some(cursor)) = (&self.cursor_shape, &self.last_cursor) {
            // SAFETY: index 2 is the mask of `cursor_fragment`.
            unsafe { encoder.setFragmentTexture_atIndex(Some(&cursor.texture), 2) };
            draw_shapes(encoder, &self.cursor, std::slice::from_ref(shape));
        }
    }
}

fn draw_shapes(encoder: &Encoder, pipeline: &Pipeline, shapes: &[Shape]) {
    if shapes.is_empty() {
        return;
    }
    encoder.setRenderPipelineState(pipeline);
    for shapes in shapes.chunks(SHAPES_PER_DRAW) {
        // SAFETY: Metal copies the shapes, laid out as in `host_windows.metal`; `shape_vertex` makes the four
        // corners of as many instances as there are shapes.
        unsafe {
            encoder.setVertexBytes_length_atIndex(NonNull::from(shapes).cast(), size_of_val(shapes), 0);
            encoder.drawPrimitives_vertexStart_vertexCount_instanceCount(
                MTLPrimitiveType::TriangleStrip,
                0,
                4,
                shapes.len(),
            );
        }
    }
}

fn mask_texture(device: &Device, mask: &CursorMask) -> Option<Texture> {
    let (columns, rows) = mask.size();
    let (width, height) = (usize::from(columns), usize::from(rows));
    // SAFETY: a mask has at least one pixel, and is far below Metal's largest texture.
    let descriptor = unsafe {
        MTLTextureDescriptor::texture2DDescriptorWithPixelFormat_width_height_mipmapped(
            MTLPixelFormat::R8Unorm,
            width,
            height,
            false,
        )
    };
    let texture = device.newTextureWithDescriptor(&descriptor)?;
    let region = MTLRegion { origin: MTLOrigin { x: 0, y: 0, z: 0 }, size: MTLSize { width, height, depth: 1 } };
    let opacity = mask.opacity();
    // SAFETY: `opacity` has `width` × `height` bytes, which Metal copies during the call.
    unsafe {
        texture.replaceRegion_mipmapLevel_withBytes_bytesPerRow(
            region,
            0,
            NonNull::from(opacity.as_slice()).cast(),
            width,
        );
    }
    Some(texture)
}

/// Colors come premultiplied by their opacity.
fn pipeline(
    device: &Device,
    library: &ProtocolObject<dyn MTLLibrary>,
    fragment: &str,
    format: MTLPixelFormat,
    operation: MTLBlendOperation,
) -> Result<Pipeline, OutputError> {
    let failed = |what: &str| OutputError::Failed(format!("Metal: {what}"));
    let function = |name: &str| library.newFunctionWithName(&NSString::from_str(name)).ok_or_else(|| failed(name));
    let descriptor = MTLRenderPipelineDescriptor::new();
    descriptor.setVertexFunction(Some(&*function("shape_vertex")?));
    descriptor.setFragmentFunction(Some(&*function(fragment)?));
    // SAFETY: attachment 0 always exists.
    let attachment = unsafe { descriptor.colorAttachments().objectAtIndexedSubscript(0) };
    attachment.setPixelFormat(format);
    attachment.setBlendingEnabled(true);
    attachment.setRgbBlendOperation(operation);
    attachment.setAlphaBlendOperation(operation);
    attachment.setSourceRGBBlendFactor(MTLBlendFactor::One);
    attachment.setSourceAlphaBlendFactor(MTLBlendFactor::One);
    attachment.setDestinationRGBBlendFactor(MTLBlendFactor::OneMinusSourceAlpha);
    attachment.setDestinationAlphaBlendFactor(MTLBlendFactor::OneMinusSourceAlpha);
    device
        .newRenderPipelineStateWithDescriptor_error(&descriptor)
        .map_err(|error| failed(&format!("pipeline {fragment}: {error}")))
}

#[cfg(test)]
mod tests {
    use super::super::render::default_device;
    use super::*;

    /// The shaders are only compiled on the client, when a stream starts.
    #[test]
    fn the_shaders_compile() {
        let Ok(device) = default_device() else {
            return;
        };
        for format in [MTLPixelFormat::BGRA8Unorm, MTLPixelFormat::RGBA16Float] {
            HostWindows::new(&device, format, Resolution::DUAL_FHD, true).map(drop).unwrap();
        }
    }
}
