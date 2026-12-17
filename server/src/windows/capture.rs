//! Duplication d'écran DXGI : l'image du bureau, recopiée dans une texture à nous, et le pointeur à part.
//!
//! L'image dupliquée est rendue à DXGI aussitôt copiée, pour ne pas retenir la composition de
//! Windows. L'accès est perdu à chaque changement de mode, au passage sur le bureau sécurisé
//! (UAC, verrouillage) ou en plein écran exclusif : on recrée alors la duplication, et tant
//! que c'est impossible le flux attend sans erreur. Seul un changement de définition arrête le flux.

use std::thread;
use std::time::Duration;

use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_SHADER_RESOURCE, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, ID3D11Device, ID3D11DeviceContext,
    ID3D11ShaderResourceView, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_MODE_ROTATION_IDENTITY, DXGI_MODE_ROTATION_UNSPECIFIED};
use windows::Win32::Graphics::Dxgi::{
    DXGI_ERROR_ACCESS_LOST, DXGI_ERROR_WAIT_TIMEOUT, DXGI_OUTDUPL_FRAME_INFO, DXGI_OUTDUPL_POINTER_SHAPE_INFO,
    DXGI_OUTDUPL_POINTER_SHAPE_TYPE_COLOR, DXGI_OUTDUPL_POINTER_SHAPE_TYPE_MASKED_COLOR,
    DXGI_OUTDUPL_POINTER_SHAPE_TYPE_MONOCHROME, IDXGIOutput1, IDXGIOutputDuplication, IDXGIResource,
};
use windows::core::Interface;

use super::cursor::{self, CursorImage, RawShape, ShapeKind};
use super::d3d::{Gpu, capture_error};
use crate::media::MediaError;

#[derive(Debug, Default)]
pub struct Pointer {
    /// Coin haut gauche de la forme, en pixels de l'écran capturé (point chaud déjà retiré par DXGI).
    pub position: (i32, i32),
    pub visible: bool,
    pub shape: Option<CursorImage>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Update {
    pub image: bool,
    pub pointer: bool,
    pub shape: bool,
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
    width: u32,
    height: u32,
    desktop: Option<Desktop>,
    pointer: Pointer,
    shape_buffer: Vec<u8>,
    is_waiting_for_access: bool,
}

impl DesktopCapture {
    pub fn new(gpu: &Gpu) -> Result<Self, MediaError> {
        let duplication = duplicate(&gpu.output, &gpu.device)?;
        let (width, height) = duplication_size(&duplication);
        Ok(Self {
            output: gpu.output.clone(),
            device: gpu.device.clone(),
            context: gpu.context.clone(),
            duplication: Some(duplication),
            width,
            height,
            desktop: None,
            pointer: Pointer::default(),
            shape_buffer: Vec::new(),
            is_waiting_for_access: false,
        })
    }

    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// L'image du bureau, `None` tant qu'aucune n'est arrivée.
    pub fn desktop_view(&self) -> Option<&ID3D11ShaderResourceView> {
        self.desktop.as_ref().map(|desktop| &desktop.view)
    }

    pub fn pointer(&self) -> &Pointer {
        &self.pointer
    }

    /// Attend au plus `timeout` un changement du bureau ou du pointeur.
    pub fn acquire(&mut self, timeout: Duration) -> Result<Update, MediaError> {
        let Some(duplication) = self.duplication.clone() else {
            self.reconnect(timeout)?;
            return Ok(Update::default());
        };
        let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
        let mut resource: Option<IDXGIResource> = None;
        let timeout_ms = u32::try_from(timeout.as_millis()).unwrap_or(u32::MAX);
        // SAFETY: `info` et `resource` vivent pendant l'appel ; l'image est rendue par ReleaseFrame ci-dessous.
        match unsafe { duplication.AcquireNextFrame(timeout_ms, &mut info, &mut resource) } {
            Ok(()) => {}
            Err(error) if error.code() == DXGI_ERROR_WAIT_TIMEOUT => return Ok(Update::default()),
            Err(error) if error.code() == DXGI_ERROR_ACCESS_LOST => {
                self.lose_access();
                return Ok(Update::default());
            }
            Err(error) => return Err(MediaError::Capture(format!("AcquireNextFrame : {error}"))),
        }
        let update = self.read_frame(&duplication, &info, resource);
        // SAFETY: une image est acquise ; `resource` n'est plus utilisée après la copie.
        match unsafe { duplication.ReleaseFrame() } {
            Err(error) if error.code() == DXGI_ERROR_ACCESS_LOST => self.lose_access(),
            Err(error) => return Err(MediaError::Capture(format!("ReleaseFrame : {error}"))),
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
            self.copy_desktop(&resource)?;
            update.image = true;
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
        Ok(update)
    }

    fn copy_desktop(&mut self, resource: &IDXGIResource) -> Result<(), MediaError> {
        let source: ID3D11Texture2D = resource.cast().map_err(capture_error("ID3D11Texture2D"))?;
        let desktop = match self.desktop.take() {
            Some(desktop) => desktop,
            None => self.create_desktop(&source)?,
        };
        // SAFETY: mêmes dimensions et même format (la copie est créée d'après la source).
        unsafe { self.context.CopyResource(&desktop.texture, &source) };
        self.desktop = Some(desktop);
        Ok(())
    }

    fn create_desktop(&self, source: &ID3D11Texture2D) -> Result<Desktop, MediaError> {
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        // SAFETY: `desc` vit pendant l'appel.
        unsafe { source.GetDesc(&mut desc) };
        if (desc.Width, desc.Height) != (self.width, self.height) {
            return Err(MediaError::Capture(format!(
                "image de {}×{} pour un écran de {}×{}",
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
        // SAFETY: `desc` décrit une texture 2D ordinaire ; sortie dans `texture`.
        unsafe { self.device.CreateTexture2D(&desc, None, Some(&mut texture)) }
            .map_err(capture_error("CreateTexture2D (bureau)"))?;
        let texture = texture.ok_or_else(|| MediaError::Capture("CreateTexture2D (bureau) : vide".to_owned()))?;
        let mut view = None;
        // SAFETY: la texture porte D3D11_BIND_SHADER_RESOURCE ; vue par défaut (tout le niveau 0).
        unsafe { self.device.CreateShaderResourceView(&texture, None, Some(&mut view)) }
            .map_err(capture_error("CreateShaderResourceView (bureau)"))?;
        let view = view.ok_or_else(|| MediaError::Capture("CreateShaderResourceView (bureau) : vide".to_owned()))?;
        Ok(Desktop { texture, view })
    }

    fn read_shape(&mut self, duplication: &IDXGIOutputDuplication, size: u32) -> Result<(), MediaError> {
        self.shape_buffer.resize(size as usize, 0);
        let mut info = DXGI_OUTDUPL_POINTER_SHAPE_INFO::default();
        let mut required = 0;
        // SAFETY: le tampon fait `size` octets, la taille annoncée par DXGI pour cette image.
        unsafe {
            duplication.GetFramePointerShape(size, self.shape_buffer.as_mut_ptr().cast(), &mut required, &mut info)
        }
        .map_err(capture_error("GetFramePointerShape"))?;
        let kind = match info.Type as i32 {
            kind if kind == DXGI_OUTDUPL_POINTER_SHAPE_TYPE_MONOCHROME.0 => ShapeKind::Monochrome,
            kind if kind == DXGI_OUTDUPL_POINTER_SHAPE_TYPE_COLOR.0 => ShapeKind::Color,
            kind if kind == DXGI_OUTDUPL_POINTER_SHAPE_TYPE_MASKED_COLOR.0 => ShapeKind::MaskedColor,
            other => {
                log::debug!("forme de pointeur inconnue : {other}");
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
        log::info!("accès à l'écran perdu (changement de mode, bureau sécurisé ?) : reprise de la capture");
        self.duplication = None;
    }

    fn reconnect(&mut self, timeout: Duration) -> Result<(), MediaError> {
        match duplicate(&self.output, &self.device) {
            Ok(duplication) => {
                let size = duplication_size(&duplication);
                if size != (self.width, self.height) {
                    return Err(MediaError::Capture(format!(
                        "la définition de l'écran est passée de {}×{} à {}×{}",
                        self.width, self.height, size.0, size.1
                    )));
                }
                self.duplication = Some(duplication);
                self.is_waiting_for_access = false;
            }
            Err(error) => {
                if !self.is_waiting_for_access {
                    log::info!("écran inaccessible pour l'instant : {error}");
                    self.is_waiting_for_access = true;
                }
                thread::sleep(timeout);
            }
        }
        Ok(())
    }
}

fn duplicate(output: &IDXGIOutput1, device: &ID3D11Device) -> Result<IDXGIOutputDuplication, MediaError> {
    // SAFETY: `device` est un périphérique D3D11 de la carte qui affiche `output`.
    let duplication = unsafe { output.DuplicateOutput(device) }.map_err(capture_error("DuplicateOutput"))?;
    // SAFETY: duplication valide.
    let desc = unsafe { duplication.GetDesc() };
    if desc.Rotation != DXGI_MODE_ROTATION_IDENTITY && desc.Rotation != DXGI_MODE_ROTATION_UNSPECIFIED {
        log::warn!("écran tourné ({:?}) : l'image part sans être redressée", desc.Rotation);
    }
    Ok(duplication)
}

fn duplication_size(duplication: &IDXGIOutputDuplication) -> (u32, u32) {
    // SAFETY: duplication valide.
    let desc = unsafe { duplication.GetDesc() };
    (desc.ModeDesc.Width, desc.ModeDesc.Height)
}
