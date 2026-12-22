//! DXGI desktop duplication: the desktop image, copied into a texture of ours, and the pointer separately.
//!
//! The duplicated image is released to DXGI as soon as it is copied, so as not to hold back Windows
//! composition. Access is lost on every mode change, when switching to the secure desktop
//! (UAC, lock screen) or in exclusive fullscreen: the duplication is then recreated, on the desktop
//! shown for the host started with Windows (see `desktop`), and while that is impossible the
//! stream waits without an error. Only a resolution change or
//! HDR being turned on (or off) in Windows stops the stream.
//!
//! With the display in HDR, the desktop is requested as Windows composes it, in linear scRGB FP16:
//! the older duplication converts it to 8-bit itself, ignoring the SDR white level.

use std::thread;
use std::time::Duration;

use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_SHADER_RESOURCE, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, ID3D11Device, ID3D11DeviceContext,
    ID3D11ShaderResourceView, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_MODE_ROTATION_IDENTITY, DXGI_MODE_ROTATION_UNSPECIFIED,
};
use windows::Win32::Graphics::Dxgi::{
    DXGI_ERROR_ACCESS_LOST, DXGI_ERROR_WAIT_TIMEOUT, DXGI_OUTDUPL_FRAME_INFO, DXGI_OUTDUPL_POINTER_SHAPE_INFO,
    DXGI_OUTDUPL_POINTER_SHAPE_TYPE_COLOR, DXGI_OUTDUPL_POINTER_SHAPE_TYPE_MASKED_COLOR,
    DXGI_OUTDUPL_POINTER_SHAPE_TYPE_MONOCHROME, IDXGIOutput1, IDXGIOutput5, IDXGIOutputDuplication, IDXGIResource,
};
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext};
use windows::core::Interface;

use super::cursor::{self, CursorImage, RawShape, ShapeKind};
use super::d3d::{Gpu, capture_error};
use super::qpc::QpcClock;
use super::window_list::to_bounds;
use super::{desktop, display};
use crate::desktop_layout::Bounds;
use crate::media::MediaError;

#[derive(Debug, Default)]
pub struct Pointer {
    /// Top-left corner of the shape, in pixels of the captured display (hotspot already removed by DXGI).
    pub position: (i32, i32),
    pub visible: bool,
    pub shape: Option<CursorImage>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Update {
    pub image: bool,
    pub pointer: bool,
    pub shape: bool,
    /// When Windows showed the new image or moved the pointer, on the server clock.
    pub shown_at_us: Option<u64>,
    /// The same for the image alone.
    pub image_shown_at_us: Option<u64>,
    /// Everything that is new in the image, once [`DesktopCapture::tell_changes`] asks for it.
    pub changed: Option<Bounds>,
}

struct Desktop {
    texture: ID3D11Texture2D,
    view: ID3D11ShaderResourceView,
}

pub struct DesktopCapture {
    output: IDXGIOutput1,
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    duplication: Option<IDXGIOutputDuplication>,
    is_hdr_display: bool,
    is_linear: bool,
    width: u32,
    height: u32,
    desktop: Option<Desktop>,
    pointer: Pointer,
    shape_buffer: Vec<u8>,
    is_waiting_for_access: bool,
    screen_frames: u32,
    clock: QpcClock,
    tells_changes: bool,
    changed_rects: Vec<RECT>,
}

impl DesktopCapture {
    pub fn new(gpu: &Gpu, is_hdr_display: bool) -> Result<Self, MediaError> {
        let (duplication, is_linear) = duplicate(&gpu.output, &gpu.device, is_hdr_display)?;
        let (width, height) = duplication_size(&duplication);
        let clock = QpcClock::new().map_err(capture_error("QueryPerformanceFrequency"))?;
        Ok(Self {
            output: gpu.output.clone(),
            device: gpu.device.clone(),
            context: gpu.context.clone(),
            duplication: Some(duplication),
            is_hdr_display,
            is_linear,
            width,
            height,
            desktop: None,
            pointer: Pointer::default(),
            shape_buffer: Vec::new(),
            is_waiting_for_access: false,
            screen_frames: 0,
            clock,
            tells_changes: false,
            changed_rects: Vec::new(),
        })
    }

    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// The desktop arrives in linear scRGB FP16, not in BGRA sRGB.
    pub fn is_linear(&self) -> bool {
        self.is_linear
    }

    /// The desktop image, `None` until one has arrived.
    pub fn desktop_view(&self) -> Option<&ID3D11ShaderResourceView> {
        self.desktop.as_ref().map(|desktop| &desktop.view)
    }

    /// `false` while the display cannot be captured, and the last image stays.
    pub fn has_access(&self) -> bool {
        self.duplication.is_some()
    }

    pub fn tell_changes(&mut self, is_told: bool) {
        self.tells_changes = is_told;
    }

    pub fn pointer(&self) -> &Pointer {
        &self.pointer
    }

    /// Frames composed by Windows since the last call, including those replaced before being acquired.
    pub fn take_screen_frames(&mut self) -> u32 {
        std::mem::take(&mut self.screen_frames)
    }

    /// Waits at most `timeout` for a change of the desktop or the pointer.
    pub fn acquire(&mut self, timeout: Duration) -> Result<Update, MediaError> {
        let Some(duplication) = self.duplication.clone() else {
            self.reconnect(timeout)?;
            return Ok(Update::default());
        };
        let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
        let mut resource: Option<IDXGIResource> = None;
        let timeout_ms = u32::try_from(timeout.as_millis()).unwrap_or(u32::MAX);
        // SAFETY: `info` and `resource` live during the call; the frame is released by ReleaseFrame below.
        match unsafe { duplication.AcquireNextFrame(timeout_ms, &mut info, &mut resource) } {
            Ok(()) => {}
            Err(error) if error.code() == DXGI_ERROR_WAIT_TIMEOUT => return Ok(Update::default()),
            Err(error) if error.code() == DXGI_ERROR_ACCESS_LOST => {
                self.lose_access();
                return Ok(Update::default());
            }
            Err(error) => return Err(MediaError::Capture(format!("AcquireNextFrame: {error}"))),
        }
        let update = self.read_frame(&duplication, &info, resource);
        // SAFETY: a frame is acquired; `resource` is no longer used after the copy.
        match unsafe { duplication.ReleaseFrame() } {
            Err(error) if error.code() == DXGI_ERROR_ACCESS_LOST => self.lose_access(),
            Err(error) => return Err(MediaError::Capture(format!("ReleaseFrame: {error}"))),
            Ok(()) => {}
        }
        update
    }

    fn read_frame(
        &mut self,
        duplication: &IDXGIOutputDuplication,
        info: &DXGI_OUTDUPL_FRAME_INFO,
        resource: Option<IDXGIResource>,
    ) -> Result<Update, MediaError> {
        let mut update = Update::default();
        if let Some(resource) = resource.filter(|_| info.LastPresentTime != 0) {
            self.screen_frames = self.screen_frames.saturating_add(info.AccumulatedFrames.max(1));
            self.copy_desktop(&resource)?;
            update.image = true;
            update.image_shown_at_us = Some(self.clock.ticks_to_server_time(info.LastPresentTime));
            update.changed = self.read_changes(duplication, info.TotalMetadataBufferSize);
        }
        if info.LastMouseUpdateTime != 0 {
            let position = (info.PointerPosition.Position.x, info.PointerPosition.Position.y);
            let visible = info.PointerPosition.Visible.as_bool();
            update.pointer = position != self.pointer.position || visible != self.pointer.visible;
            (self.pointer.position, self.pointer.visible) = (position, visible);
        }
        if info.PointerShapeBufferSize > 0 {
            self.read_shape(duplication, info.PointerShapeBufferSize)?;
            update.shape = true;
            update.pointer |= self.pointer.visible;
        }
        let image_qpc = if update.image { info.LastPresentTime } else { 0 };
        let pointer_qpc = if update.pointer { info.LastMouseUpdateTime } else { 0 };
        let shown_qpc = image_qpc.max(pointer_qpc);
        update.shown_at_us = (shown_qpc > 0).then(|| self.clock.ticks_to_server_time(shown_qpc));
        Ok(update)
    }

    /// `None` if Windows moved parts of the last image rather than drawing them again: those are not listed.
    fn read_changes(&mut self, duplication: &IDXGIOutputDuplication, size: u32) -> Option<Bounds> {
        if !self.tells_changes || size == 0 {
            return None;
        }
        let capacity = (size as usize).div_ceil(size_of::<RECT>());
        self.changed_rects.resize(capacity, RECT::default());
        let mut used = 0;
        // SAFETY: the buffer holds at least `size` bytes, enough for everything DXGI tells about this frame.
        unsafe { duplication.GetFrameDirtyRects(size, self.changed_rects.as_mut_ptr(), &mut used) }.ok()?;
        if used < size {
            return None;
        }
        let rects = self.changed_rects.iter().take(used as usize / size_of::<RECT>()).map(to_bounds);
        rects.reduce(|all, rect| all.around(&rect))
    }

    fn copy_desktop(&mut self, resource: &IDXGIResource) -> Result<(), MediaError> {
        let source: ID3D11Texture2D = resource.cast().map_err(capture_error("ID3D11Texture2D"))?;
        let desktop = match self.desktop.take() {
            Some(desktop) => desktop,
            None => self.create_desktop(&source)?,
        };
        // SAFETY: same dimensions and same format (the copy is created from the source).
        unsafe { self.context.CopyResource(&desktop.texture, &source) };
        self.desktop = Some(desktop);
        Ok(())
    }

    fn create_desktop(&self, source: &ID3D11Texture2D) -> Result<Desktop, MediaError> {
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        // SAFETY: `desc` lives during the call.
        unsafe { source.GetDesc(&mut desc) };
        if (desc.Width, desc.Height) != (self.width, self.height) {
            return Err(MediaError::Capture(format!(
                "{}x{} frame for a {}x{} display",
                desc.Width, desc.Height, self.width, self.height
            )));
        }
        desc.MipLevels = 1;
        desc.ArraySize = 1;
        desc.Usage = D3D11_USAGE_DEFAULT;
        desc.BindFlags = D3D11_BIND_SHADER_RESOURCE.0 as u32;
        desc.CPUAccessFlags = 0;
        desc.MiscFlags = 0;
        let mut texture = None;
        // SAFETY: `desc` describes an ordinary 2D texture; output into `texture`.
        unsafe { self.device.CreateTexture2D(&desc, None, Some(&mut texture)) }
            .map_err(capture_error("CreateTexture2D (bureau)"))?;
        let texture = texture.ok_or_else(|| MediaError::Capture("CreateTexture2D (desktop): empty".to_owned()))?;
        let mut view = None;
        // SAFETY: the texture has D3D11_BIND_SHADER_RESOURCE; default view (all of level 0).
        unsafe { self.device.CreateShaderResourceView(&texture, None, Some(&mut view)) }
            .map_err(capture_error("CreateShaderResourceView (bureau)"))?;
        let view = view.ok_or_else(|| MediaError::Capture("CreateShaderResourceView (desktop): empty".to_owned()))?;
        Ok(Desktop { texture, view })
    }

    fn read_shape(&mut self, duplication: &IDXGIOutputDuplication, size: u32) -> Result<(), MediaError> {
        self.shape_buffer.resize(size as usize, 0);
        let mut info = DXGI_OUTDUPL_POINTER_SHAPE_INFO::default();
        let mut required = 0;
        // SAFETY: the buffer is `size` bytes, the size DXGI reported for this shape.
        unsafe {
            duplication.GetFramePointerShape(size, self.shape_buffer.as_mut_ptr().cast(), &mut required, &mut info)
        }
        .map_err(capture_error("GetFramePointerShape"))?;
        let kind = match info.Type as i32 {
            kind if kind == DXGI_OUTDUPL_POINTER_SHAPE_TYPE_MONOCHROME.0 => ShapeKind::Monochrome,
            kind if kind == DXGI_OUTDUPL_POINTER_SHAPE_TYPE_COLOR.0 => ShapeKind::Color,
            kind if kind == DXGI_OUTDUPL_POINTER_SHAPE_TYPE_MASKED_COLOR.0 => ShapeKind::MaskedColor,
            other => {
                log::debug!("Unknown pointer shape: {other}");
                self.pointer.shape = None;
                return Ok(());
            }
        };
        let raw = RawShape {
            kind,
            width: info.Width,
            height: info.Height,
            pitch: info.Pitch,
            data: &self.shape_buffer[..required.min(size) as usize],
        };
        self.pointer.shape = cursor::to_image(&raw);
        Ok(())
    }

    fn lose_access(&mut self) {
        log::info!("Display access lost (mode change or secure desktop?), restarting capture");
        self.duplication = None;
    }

    fn reconnect(&mut self, timeout: Duration) -> Result<(), MediaError> {
        if display::query(&self.output).is_hdr != self.is_hdr_display {
            return Err(MediaError::Capture("display HDR was turned on or off in Windows".to_owned()));
        }
        match duplicate(&self.output, &self.device, self.is_hdr_display) {
            Ok((duplication, is_linear)) => {
                let size = duplication_size(&duplication);
                if size != (self.width, self.height) {
                    return Err(MediaError::Capture(format!(
                        "display resolution changed from {}x{} to {}x{}",
                        self.width, self.height, size.0, size.1
                    )));
                }
                if is_linear != self.is_linear {
                    return Err(MediaError::Capture("desktop format changed during the stream".to_owned()));
                }
                self.duplication = Some(duplication);
                self.is_waiting_for_access = false;
            }
            Err(error) => {
                if !self.is_waiting_for_access {
                    log::info!("Display not accessible yet: {error}");
                    self.is_waiting_for_access = true;
                }
                thread::sleep(timeout);
            }
        }
        Ok(())
    }
}

/// Returns the duplication, and `true` if the desktop arrives in scRGB FP16.
fn duplicate(
    output: &IDXGIOutput1,
    device: &ID3D11Device,
    is_hdr_display: bool,
) -> Result<(IDXGIOutputDuplication, bool), MediaError> {
    desktop::attach_to_input_desktop();
    if is_hdr_display {
        match duplicate_fp16(output, device) {
            Ok(duplication) => return Ok((check_rotation(duplication), true)),
            Err(error) => log::warn!("HDR capture unavailable, falling back to 8-bit capture: {error}"),
        }
    }
    // SAFETY: `device` is a D3D11 device of the GPU that drives `output`.
    let duplication = unsafe { output.DuplicateOutput(device) }.map_err(capture_error("DuplicateOutput"))?;
    Ok((check_rotation(duplication), false))
}

/// DuplicateOutput1 only accepts a "per monitor DPI aware v2" thread.
fn duplicate_fp16(output: &IDXGIOutput1, device: &ID3D11Device) -> Result<IDXGIOutputDuplication, MediaError> {
    let output: IDXGIOutput5 = output.cast().map_err(capture_error("IDXGIOutput5"))?;
    // SAFETY: only changes this thread's DPI awareness; the previous value is restored after the call.
    let previous = unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    // SAFETY: `device` is a D3D11 device of the GPU that drives `output`; a single format offered.
    let duplication = unsafe { output.DuplicateOutput1(device, 0, &[DXGI_FORMAT_R16G16B16A16_FLOAT]) };
    if !previous.0.is_null() {
        // SAFETY: restores the context returned by the previous call.
        unsafe { SetThreadDpiAwarenessContext(previous) };
    }
    duplication.map_err(capture_error("DuplicateOutput1"))
}

fn check_rotation(duplication: IDXGIOutputDuplication) -> IDXGIOutputDuplication {
    // SAFETY: valid duplication.
    let desc = unsafe { duplication.GetDesc() };
    if desc.Rotation != DXGI_MODE_ROTATION_IDENTITY && desc.Rotation != DXGI_MODE_ROTATION_UNSPECIFIED {
        log::warn!("Display is rotated ({:?}): frames are sent unrotated", desc.Rotation);
    }
    duplication
}

fn duplication_size(duplication: &IDXGIOutputDuplication) -> (u32, u32) {
    // SAFETY: valid duplication.
    let desc = unsafe { duplication.GetDesc() };
    (desc.ModeDesc.Width, desc.ModeDesc.Height)
}
