//! Converts the desktop image to YUV on the GPU (D3D11 compute shader), pointer included,
//! reduced to the stream's resolution when it is smaller than the desktop's: into NVENC's planes
//! texture, or into a texture of a video format for the other encoders.

use std::mem;

use windows::Win32::Graphics::Direct3D::Fxc::{
    D3DCOMPILE_ENABLE_STRICTNESS, D3DCOMPILE_OPTIMIZATION_LEVEL3, D3DCompile,
};
use windows::Win32::Graphics::Direct3D::ID3DBlob;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_CONSTANT_BUFFER, D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_BIND_UNORDERED_ACCESS,
    D3D11_BUFFER_DESC, D3D11_SUBRESOURCE_DATA, D3D11_TEX2D_UAV1, D3D11_TEXTURE2D_DESC, D3D11_UAV_DIMENSION_TEXTURE2D,
    D3D11_UNORDERED_ACCESS_VIEW_DESC1, D3D11_UNORDERED_ACCESS_VIEW_DESC1_0, D3D11_USAGE_DEFAULT, D3D11_USAGE_IMMUTABLE,
    ID3D11Buffer, ID3D11ComputeShader, ID3D11Device, ID3D11Device3, ID3D11DeviceContext, ID3D11ShaderResourceView,
    ID3D11Texture2D, ID3D11UnorderedAccessView,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT, DXGI_FORMAT_AYUV, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_NV12, DXGI_FORMAT_P010, DXGI_FORMAT_R8_UINT,
    DXGI_FORMAT_R8G8_UINT, DXGI_FORMAT_R16_UINT, DXGI_FORMAT_R16G16_UINT, DXGI_FORMAT_R32_UINT, DXGI_FORMAT_Y410,
    DXGI_SAMPLE_DESC,
};
use windows::core::{Interface, PCSTR, s};

use super::capture::Pointer;
use super::color::{Coefficients, Colorimetry, PlaneLayout, VideoSurface};
use super::cursor::{BlendMode, CursorImage};
use super::d3d::capture_error;
use crate::media::MediaError;

const SHADER: &str = include_str!("convert.hlsl");
/// The shader's `numthreads`.
const GROUP_SIZE: u32 = 16;

const CURSOR_NONE: u32 = 0;
const CURSOR_BLEND: u32 = 1;
const CURSOR_XOR: u32 = 2;

const PACKING_AYUV: u32 = 1;
const PACKING_Y410: u32 = 2;

/// convert.hlsl's registers: `planes` (NVENC), `luma` and `chroma` (NV12, P010), `packed` (AYUV, Y410).
const PLANES_SLOT: u32 = 0;
const LUMA_SLOT: u32 = 1;
const PACKED_SLOT: u32 = 3;

/// convert.hlsl's `cbuffer Params`, field by field (16-byte registers).
#[repr(C)]
#[derive(Default)]
struct Constants {
    cursor_origin: [i32; 2],
    cursor_size: [u32; 2],
    cursor_mode: u32,
    is_444: u32,
    max_value: u32,
    shift: u32,
    is_linear_input: u32,
    is_pq_output: u32,
    sdr_white_nits: f32,
    packing: u32,
    y: [f32; 4],
    u: [f32; 4],
    v: [f32; 4],
    output_size: [u32; 2],
    /// Desktop pixels per stream pixel, horizontally and vertically (1 when not reduced).
    source_scale: [f32; 2],
}

const _: () = assert!(mem::size_of::<Constants>().is_multiple_of(16));

struct Cursor {
    view: ID3D11ShaderResourceView,
    size: [u32; 2],
    mode: u32,
}

/// What the shader receives and what it must produce.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColorPath {
    /// Desktop in linear scRGB FP16 (display in HDR) rather than BGRA sRGB.
    pub is_linear_input: bool,
    pub output: Colorimetry,
    pub sdr_white_nits: f32,
}

/// The texture the shader writes, and its views bound from `first_slot` on.
struct Output {
    texture: ID3D11Texture2D,
    first_slot: u32,
    views: Vec<Option<ID3D11UnorderedAccessView>>,
    unbound: Vec<Option<ID3D11UnorderedAccessView>>,
}

impl Output {
    fn new(texture: ID3D11Texture2D, first_slot: u32, views: Vec<ID3D11UnorderedAccessView>) -> Self {
        let unbound = vec![None; views.len()];
        Self { texture, first_slot, views: views.into_iter().map(Some).collect(), unbound }
    }
}

pub struct Converter {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    shader: ID3D11ComputeShader,
    constants: ID3D11Buffer,
    output: Output,
    cursor: Option<Cursor>,
    layout: PlaneLayout,
    values: Constants,
}

impl Converter {
    /// For NVENC: every plane in one R8 or R16_UINT texture (see [`PlaneLayout`]).
    /// `source`: the desktop's size; `layout`: the stream's, at most as large.
    pub fn new(
        device: &ID3D11Device,
        context: &ID3D11DeviceContext,
        source: (u32, u32),
        layout: PlaneLayout,
        color: ColorPath,
    ) -> Result<Self, MediaError> {
        let planes = planes_texture(device, layout)?;
        let mut planes_view = None;
        // SAFETY: the texture has D3D11_BIND_UNORDERED_ACCESS; default view (level 0, the texture's format).
        unsafe { device.CreateUnorderedAccessView(&planes, None, Some(&mut planes_view)) }
            .map_err(capture_error("CreateUnorderedAccessView"))?;
        let planes_view = planes_view.ok_or_else(|| empty("CreateUnorderedAccessView"))?;
        let output = Output::new(planes, PLANES_SLOT, vec![planes_view]);
        let values = constants(source, layout, layout.coefficients(color.output), color);
        Self::with_output(device, context, s!("main"), output, layout, values)
    }

    /// For the other encoders: a texture of `surface`'s format.
    pub fn for_video(
        device: &ID3D11Device,
        context: &ID3D11DeviceContext,
        source: (u32, u32),
        layout: PlaneLayout,
        surface: VideoSurface,
        color: ColorPath,
    ) -> Result<Self, MediaError> {
        let texture = video_texture(device, layout, surface)?;
        let (entry, output) = if surface.is_packed() {
            (
                s!("video_444"),
                Output::new(texture.clone(), PACKED_SLOT, vec![plane_view(device, &texture, surface, 0)?]),
            )
        } else {
            let views = vec![plane_view(device, &texture, surface, 0)?, plane_view(device, &texture, surface, 1)?];
            (s!("video_420"), Output::new(texture, LUMA_SLOT, views))
        };
        let mut values = constants(source, layout, layout.video_coefficients(color.output, surface), color);
        values.packing = match surface {
            VideoSurface::Ayuv => PACKING_AYUV,
            VideoSurface::Y410 => PACKING_Y410,
            VideoSurface::Nv12 | VideoSurface::P010 => 0,
        };
        Self::with_output(device, context, entry, output, layout, values)
    }

    fn with_output(
        device: &ID3D11Device,
        context: &ID3D11DeviceContext,
        entry: PCSTR,
        output: Output,
        layout: PlaneLayout,
        values: Constants,
    ) -> Result<Self, MediaError> {
        Ok(Self {
            device: device.clone(),
            context: context.clone(),
            shader: compile(device, entry)?,
            constants: constant_buffer(device)?,
            output,
            cursor: None,
            layout,
            values,
        })
    }

    /// The texture the encoder reads: registered with CUDA for NVENC.
    pub fn texture(&self) -> &ID3D11Texture2D {
        &self.output.texture
    }

    /// Copies the converted frame into the top-left corner of `texture`, of the same format and at
    /// least as large (Quick Sync wants dimensions aligned to 16), on the GPU.
    pub fn copy_to(&self, texture: &ID3D11Texture2D) {
        // SAFETY: both textures live during the call and share their format (see `encoder_texture`);
        // the whole source fits in the destination.
        unsafe { self.context.CopySubresourceRegion(texture, 0, 0, 0, 0, &self.output.texture, 0, None) };
    }

    pub fn set_cursor(&mut self, image: Option<&CursorImage>) -> Result<(), MediaError> {
        self.cursor = image.map(|image| self.upload_cursor(image)).transpose()?;
        Ok(())
    }

    fn upload_cursor(&self, image: &CursorImage) -> Result<Cursor, MediaError> {
        let desc = D3D11_TEXTURE2D_DESC {
            Width: image.width,
            Height: image.height,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_IMMUTABLE,
            BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
            ..Default::default()
        };
        let data = D3D11_SUBRESOURCE_DATA {
            pSysMem: image.pixels.as_ptr().cast(),
            SysMemPitch: image.width * 4,
            SysMemSlicePitch: 0,
        };
        let mut texture = None;
        // SAFETY: `pixels` holds `height` rows of `width * 4` bytes (see CursorImage), read during the call.
        unsafe { self.device.CreateTexture2D(&desc, Some(&data), Some(&mut texture)) }
            .map_err(capture_error("CreateTexture2D (pointeur)"))?;
        let texture = texture.ok_or_else(|| empty("CreateTexture2D (pointeur)"))?;
        let mut view = None;
        // SAFETY: texture readable by shaders; default view.
        unsafe { self.device.CreateShaderResourceView(&texture, None, Some(&mut view)) }
            .map_err(capture_error("CreateShaderResourceView (pointeur)"))?;
        let mode = match image.mode {
            BlendMode::Blend => CURSOR_BLEND,
            BlendMode::Xor => CURSOR_XOR,
        };
        Ok(Cursor {
            view: view.ok_or_else(|| empty("CreateShaderResourceView (pointeur)"))?,
            size: [image.width, image.height],
            mode,
        })
    }

    /// Writes the planes of `desktop`, pointer included, into the planes texture.
    pub fn convert(&mut self, desktop: &ID3D11ShaderResourceView, pointer: &Pointer) -> Result<(), MediaError> {
        let cursor = self.cursor.as_ref().filter(|_| pointer.visible);
        self.values.cursor_mode = cursor.map_or(CURSOR_NONE, |cursor| cursor.mode);
        self.values.cursor_size = cursor.map_or([0, 0], |cursor| cursor.size);
        self.values.cursor_origin = [pointer.position.0, pointer.position.1];
        let views = [Some(desktop.clone()), cursor.map(|cursor| cursor.view.clone())];
        let context = &self.context;
        let output = &self.output;
        let view_count = output.views.len() as u32;
        // SAFETY: all bound resources live during the call; `values` matches `cbuffer Params`; the view
        // arrays hold `view_count` entries.
        unsafe {
            context.UpdateSubresource(&self.constants, 0, None, (&raw const self.values).cast(), 0, 0);
            context.CSSetShader(&self.shader, None);
            context.CSSetConstantBuffers(0, Some(&[Some(self.constants.clone())]));
            context.CSSetShaderResources(0, Some(&views));
            context.CSSetUnorderedAccessViews(output.first_slot, view_count, Some(output.views.as_ptr()), None);
            context.Dispatch(self.layout.width.div_ceil(GROUP_SIZE), self.layout.height.div_ceil(GROUP_SIZE), 1);
            context.CSSetUnorderedAccessViews(output.first_slot, view_count, Some(output.unbound.as_ptr()), None);
            context.CSSetShaderResources(0, Some(&[None, None]));
            // Submits the work right away: CUDA waits for the conversion to finish before copying the planes.
            context.Flush();
        }
        Ok(())
    }
}

fn constants(source: (u32, u32), layout: PlaneLayout, coefficients: Coefficients, color: ColorPath) -> Constants {
    Constants {
        is_444: u32::from(layout.texture_height() == layout.height * 3),
        max_value: coefficients.max_value,
        shift: coefficients.shift,
        is_linear_input: u32::from(color.is_linear_input),
        is_pq_output: u32::from(color.output == Colorimetry::Hdr10),
        sdr_white_nits: color.sdr_white_nits,
        y: coefficients.y,
        u: coefficients.u,
        v: coefficients.v,
        output_size: [layout.width, layout.height],
        source_scale: [source.0 as f32 / layout.width as f32, source.1 as f32 / layout.height as f32],
        ..Default::default()
    }
}

fn empty(call: &str) -> MediaError {
    MediaError::Capture(format!("{call}: no object returned"))
}

fn compile(device: &ID3D11Device, entry: PCSTR) -> Result<ID3D11ComputeShader, MediaError> {
    let (mut code, mut errors): (Option<ID3DBlob>, Option<ID3DBlob>) = (None, None);
    // SAFETY: `SHADER` is read during the call; the output blobs live after it.
    let compiled = unsafe {
        D3DCompile(
            SHADER.as_ptr().cast(),
            SHADER.len(),
            s!("convert.hlsl"),
            None,
            None,
            entry,
            s!("cs_5_0"),
            D3DCOMPILE_OPTIMIZATION_LEVEL3 | D3DCOMPILE_ENABLE_STRICTNESS,
            0,
            &mut code,
            Some(&mut errors),
        )
    };
    if let Err(error) = compiled {
        let detail = errors.as_ref().map(blob_bytes).map(String::from_utf8_lossy).unwrap_or_default();
        return Err(MediaError::Capture(format!("convert.hlsl compilation: {error} {detail}")));
    }
    let code = code.ok_or_else(|| empty("D3DCompile"))?;
    let mut shader = None;
    // SAFETY: `code` is the cs_5_0 binary D3DCompile just produced.
    unsafe { device.CreateComputeShader(blob_bytes(&code), None, Some(&mut shader)) }
        .map_err(capture_error("CreateComputeShader"))?;
    shader.ok_or_else(|| empty("CreateComputeShader"))
}

fn blob_bytes(blob: &ID3DBlob) -> &[u8] {
    // SAFETY: a blob keeps `GetBufferSize` bytes at `GetBufferPointer` while it lives.
    unsafe { std::slice::from_raw_parts(blob.GetBufferPointer().cast(), blob.GetBufferSize()) }
}

fn constant_buffer(device: &ID3D11Device) -> Result<ID3D11Buffer, MediaError> {
    let desc = D3D11_BUFFER_DESC {
        ByteWidth: mem::size_of::<Constants>() as u32,
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
        ..Default::default()
    };
    let mut buffer = None;
    // SAFETY: `desc` describes a constant buffer whose size is a multiple of 16.
    unsafe { device.CreateBuffer(&desc, None, Some(&mut buffer)) }.map_err(capture_error("CreateBuffer"))?;
    buffer.ok_or_else(|| empty("CreateBuffer"))
}

fn planes_texture(device: &ID3D11Device, layout: PlaneLayout) -> Result<ID3D11Texture2D, MediaError> {
    let format: DXGI_FORMAT = match layout.bytes_per_sample() {
        1 => DXGI_FORMAT_R8_UINT,
        _ => DXGI_FORMAT_R16_UINT,
    };
    let desc = D3D11_TEXTURE2D_DESC {
        Width: layout.width,
        Height: layout.texture_height(),
        MipLevels: 1,
        ArraySize: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: D3D11_BIND_UNORDERED_ACCESS.0 as u32,
        ..Default::default()
    };
    let mut texture = None;
    // SAFETY: `desc` describes an ordinary 2D texture; output into `texture`.
    unsafe { device.CreateTexture2D(&desc, None, Some(&mut texture)) }
        .map_err(capture_error("CreateTexture2D (plans)"))?;
    texture.ok_or_else(|| empty("CreateTexture2D (plans)"))
}

fn video_texture(
    device: &ID3D11Device,
    layout: PlaneLayout,
    surface: VideoSurface,
) -> Result<ID3D11Texture2D, MediaError> {
    create_video_texture(device, layout.width, layout.height, surface, D3D11_BIND_UNORDERED_ACCESS.0 as u32)
}

/// The texture handed to AMF or Quick Sync, which [`Converter::copy_to`] fills: a render target,
/// as OBS and FFmpeg give it to them (Y410 cannot be one), rather than the converter's own.
/// `width` and `height` are at least the frame's.
pub fn encoder_texture(
    device: &ID3D11Device,
    width: u32,
    height: u32,
    surface: VideoSurface,
) -> Result<ID3D11Texture2D, MediaError> {
    let bind = if surface == VideoSurface::Y410 { D3D11_BIND_SHADER_RESOURCE } else { D3D11_BIND_RENDER_TARGET };
    create_video_texture(device, width, height, surface, bind.0 as u32)
}

fn create_video_texture(
    device: &ID3D11Device,
    width: u32,
    height: u32,
    surface: VideoSurface,
    bind_flags: u32,
) -> Result<ID3D11Texture2D, MediaError> {
    let format = match surface {
        VideoSurface::Nv12 => DXGI_FORMAT_NV12,
        VideoSurface::P010 => DXGI_FORMAT_P010,
        VideoSurface::Ayuv => DXGI_FORMAT_AYUV,
        VideoSurface::Y410 => DXGI_FORMAT_Y410,
    };
    let desc = D3D11_TEXTURE2D_DESC {
        Width: width,
        Height: height,
        MipLevels: 1,
        ArraySize: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: bind_flags,
        ..Default::default()
    };
    let mut texture = None;
    // SAFETY: `desc` describes a 2D video texture (even dimensions checked by PlaneLayout in 4:2:0).
    unsafe { device.CreateTexture2D(&desc, None, Some(&mut texture)) }
        .map_err(capture_error("CreateTexture2D (video)"))?;
    texture.ok_or_else(|| empty("CreateTexture2D (video)"))
}

/// The view of one plane of a video texture: the format picks the samples, `plane` the plane.
fn plane_view(
    device: &ID3D11Device,
    texture: &ID3D11Texture2D,
    surface: VideoSurface,
    plane: u32,
) -> Result<ID3D11UnorderedAccessView, MediaError> {
    let format = match (surface, plane) {
        (VideoSurface::Nv12, 0) => DXGI_FORMAT_R8_UINT,
        (VideoSurface::Nv12, _) => DXGI_FORMAT_R8G8_UINT,
        (VideoSurface::P010, 0) => DXGI_FORMAT_R16_UINT,
        (VideoSurface::P010, _) => DXGI_FORMAT_R16G16_UINT,
        (VideoSurface::Ayuv | VideoSurface::Y410, _) => DXGI_FORMAT_R32_UINT,
    };
    let desc = D3D11_UNORDERED_ACCESS_VIEW_DESC1 {
        Format: format,
        ViewDimension: D3D11_UAV_DIMENSION_TEXTURE2D,
        Anonymous: D3D11_UNORDERED_ACCESS_VIEW_DESC1_0 {
            Texture2D: D3D11_TEX2D_UAV1 { MipSlice: 0, PlaneSlice: plane },
        },
    };
    let device: ID3D11Device3 = device.cast().map_err(capture_error("ID3D11Device3"))?;
    let mut view = None;
    // SAFETY: `desc` names a format and a plane that DXGI documents as valid UAV views of this video format.
    unsafe { device.CreateUnorderedAccessView1(texture, Some(&desc), Some(&mut view)) }
        .map_err(capture_error("CreateUnorderedAccessView1"))?;
    let view = view.ok_or_else(|| empty("CreateUnorderedAccessView1"))?;
    view.cast().map_err(capture_error("ID3D11UnorderedAccessView"))
}
