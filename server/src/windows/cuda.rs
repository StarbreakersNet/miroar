//! API pilote de CUDA (nvcuda.dll), réduite à ce qu'il faut pour donner une texture D3D11 à NVENC.
//!
//! NVENC refuse le YUV 4:4:4 10 bits venant d'une texture D3D11. La texture des plans est donc
//! enregistrée auprès de CUDA et recopiée à chaque image (copie dans la carte, sans passer par
//! la mémoire centrale) dans un tampon CUDA, que NVENC encode dans une session ouverte sur le
//! contexte CUDA de la même carte. Toutes les voies (4:4:4 et 4:2:0, 8 et 10 bits) passent par là.

use std::ffi::c_void;
use std::ptr;

use windows::Win32::Graphics::Direct3D11::ID3D11Texture2D;
use windows::Win32::Graphics::Dxgi::IDXGIAdapter;
use windows::core::Interface;

use super::color::PlaneLayout;
use super::dll::Library;
use crate::media::MediaError;

type CuResult = i32;
type CuDevice = i32;
pub type CuContext = *mut c_void;
type CuGraphicsResource = *mut c_void;
type CuArray = *mut c_void;
pub type CuDevicePtr = u64;

const CUDA_SUCCESS: CuResult = 0;
const CU_CTX_SCHED_BLOCKING_SYNC: u32 = 0x04;
const CU_GRAPHICS_REGISTER_FLAGS_NONE: u32 = 0;
const CU_MEMORYTYPE_DEVICE: u32 = 2;
const CU_MEMORYTYPE_ARRAY: u32 = 3;
/// Alignement des lignes du tampon : 16 octets, le plus grand que permet cuMemAllocPitch.
const PITCH_ELEMENT_BYTES: u32 = 16;

/// `CUDA_MEMCPY2D` de cuda.h.
#[repr(C)]
struct Memcpy2d {
    src_x_in_bytes: usize,
    src_y: usize,
    src_memory_type: u32,
    src_host: *const c_void,
    src_device: CuDevicePtr,
    src_array: CuArray,
    src_pitch: usize,
    dst_x_in_bytes: usize,
    dst_y: usize,
    dst_memory_type: u32,
    dst_host: *mut c_void,
    dst_device: CuDevicePtr,
    dst_array: CuArray,
    dst_pitch: usize,
    width_in_bytes: usize,
    height: usize,
}

const _: () = assert!(size_of::<Memcpy2d>() == 128);

struct Functions {
    init: unsafe extern "system" fn(u32) -> CuResult,
    d3d11_get_device: unsafe extern "system" fn(*mut CuDevice, *mut c_void) -> CuResult,
    ctx_create: unsafe extern "system" fn(*mut CuContext, u32, CuDevice) -> CuResult,
    ctx_destroy: unsafe extern "system" fn(CuContext) -> CuResult,
    ctx_push: unsafe extern "system" fn(CuContext) -> CuResult,
    ctx_pop: unsafe extern "system" fn(*mut CuContext) -> CuResult,
    mem_alloc_pitch: unsafe extern "system" fn(*mut CuDevicePtr, *mut usize, usize, usize, u32) -> CuResult,
    mem_free: unsafe extern "system" fn(CuDevicePtr) -> CuResult,
    register_d3d11: unsafe extern "system" fn(*mut CuGraphicsResource, *mut c_void, u32) -> CuResult,
    unregister: unsafe extern "system" fn(CuGraphicsResource) -> CuResult,
    map: unsafe extern "system" fn(u32, *mut CuGraphicsResource, *mut c_void) -> CuResult,
    unmap: unsafe extern "system" fn(u32, *mut CuGraphicsResource, *mut c_void) -> CuResult,
    mapped_array: unsafe extern "system" fn(*mut CuArray, CuGraphicsResource, u32, u32) -> CuResult,
    memcpy_2d: unsafe extern "system" fn(*const Memcpy2d) -> CuResult,
}

impl Functions {
    fn load(library: &Library) -> Result<Self, String> {
        // SAFETY: chaque type est celui que déclare cuda.h (ou cudaD3D11.h) pour ce symbole, en convention CUDAAPI (__stdcall).
        unsafe {
            Ok(Self {
                init: library.symbol("cuInit\0")?,
                d3d11_get_device: library.symbol("cuD3D11GetDevice\0")?,
                ctx_create: library.symbol("cuCtxCreate_v2\0")?,
                ctx_destroy: library.symbol("cuCtxDestroy_v2\0")?,
                ctx_push: library.symbol("cuCtxPushCurrent_v2\0")?,
                ctx_pop: library.symbol("cuCtxPopCurrent_v2\0")?,
                mem_alloc_pitch: library.symbol("cuMemAllocPitch_v2\0")?,
                mem_free: library.symbol("cuMemFree_v2\0")?,
                register_d3d11: library.symbol("cuGraphicsD3D11RegisterResource\0")?,
                unregister: library.symbol("cuGraphicsUnregisterResource\0")?,
                map: library.symbol("cuGraphicsMapResources\0")?,
                unmap: library.symbol("cuGraphicsUnmapResources\0")?,
                mapped_array: library.symbol("cuGraphicsSubResourceGetMappedArray\0")?,
                memcpy_2d: library.symbol("cuMemcpy2D_v2\0")?,
            })
        }
    }
}

fn check(result: CuResult, call: &str) -> Result<(), MediaError> {
    if result == CUDA_SUCCESS { Ok(()) } else { Err(MediaError::Encoder(format!("{call}: CUDA error {result}"))) }
}

/// Le contexte CUDA de la carte qui capture, la texture des plans enregistrée, et le tampon que lit NVENC.
pub struct CudaInterop {
    functions: Functions,
    context: CuContext,
    texture: CuGraphicsResource,
    buffer: CuDevicePtr,
    pitch: usize,
    row_bytes: usize,
    rows: usize,
    /// Gardée en vie tant que CUDA l'a enregistrée.
    registered_texture: Option<ID3D11Texture2D>,
    _library: Library,
}

// SAFETY: le contexte CUDA n'est attaché à aucun fil : chaque appel l'active (push) puis le retire (pop).
unsafe impl Send for CudaInterop {}

impl CudaInterop {
    pub fn new(adapter: &IDXGIAdapter) -> Result<Self, MediaError> {
        let library = Library::load("nvcuda.dll").map_err(MediaError::Encoder)?;
        let functions = Functions::load(&library).map_err(MediaError::Encoder)?;
        let context = create_context(&functions, adapter)?;
        Ok(Self {
            functions,
            context,
            texture: ptr::null_mut(),
            buffer: 0,
            pitch: 0,
            row_bytes: 0,
            rows: 0,
            registered_texture: None,
            _library: library,
        })
    }

    pub fn context(&self) -> CuContext {
        self.context
    }

    pub fn buffer(&self) -> CuDevicePtr {
        self.buffer
    }

    /// Écart en octets entre deux lignes du tampon (aligné par CUDA).
    pub fn pitch(&self) -> u32 {
        self.pitch as u32
    }

    /// `texture` porte tous les plans, l'un sous l'autre (voir [`PlaneLayout`]).
    pub fn register(&mut self, texture: &ID3D11Texture2D, layout: PlaneLayout) -> Result<(), MediaError> {
        self.row_bytes = layout.row_bytes() as usize;
        self.rows = layout.texture_height() as usize;
        self.registered_texture = Some(texture.clone());
        self.with_context(|this| {
            let functions = &this.functions;
            // SAFETY: la texture vit au moins jusqu'au Drop de `self`, qui la désenregistre.
            let result = unsafe {
                (functions.register_d3d11)(&mut this.texture, texture.as_raw(), CU_GRAPHICS_REGISTER_FLAGS_NONE)
            };
            check(result, "cuGraphicsD3D11RegisterResource")?;
            // SAFETY: les pointeurs de sortie sont des champs de `self` ; libéré dans Drop.
            let result = unsafe {
                (functions.mem_alloc_pitch)(
                    &mut this.buffer,
                    &mut this.pitch,
                    this.row_bytes,
                    this.rows,
                    PITCH_ELEMENT_BYTES,
                )
            };
            check(result, "cuMemAllocPitch")
        })
    }

    /// Recopie la texture dans le tampon. CUDA attend la fin du travail D3D11 en cours sur la texture.
    pub fn copy_texture(&mut self) -> Result<(), MediaError> {
        self.with_context(|this| {
            let functions = &this.functions;
            // SAFETY: `texture` est enregistrée ; le flux nul sérialise avec NVENC, qui lit ensuite le tampon.
            check(unsafe { (functions.map)(1, &mut this.texture, ptr::null_mut()) }, "cuGraphicsMapResources")?;
            let copied = this.copy_mapped();
            // SAFETY: la ressource est projetée juste au-dessus.
            let unmapped = unsafe { (functions.unmap)(1, &mut this.texture, ptr::null_mut()) };
            copied.and(check(unmapped, "cuGraphicsUnmapResources"))
        })
    }

    fn copy_mapped(&self) -> Result<(), MediaError> {
        let mut array: CuArray = ptr::null_mut();
        // SAFETY: la ressource est projetée par l'appelant ; sous-ressource 0, niveau 0 (texture sans mipmap).
        let result = unsafe { (self.functions.mapped_array)(&mut array, self.texture, 0, 0) };
        check(result, "cuGraphicsSubResourceGetMappedArray")?;
        let copy = Memcpy2d {
            src_x_in_bytes: 0,
            src_y: 0,
            src_memory_type: CU_MEMORYTYPE_ARRAY,
            src_host: ptr::null(),
            src_device: 0,
            src_array: array,
            src_pitch: 0,
            dst_x_in_bytes: 0,
            dst_y: 0,
            dst_memory_type: CU_MEMORYTYPE_DEVICE,
            dst_host: ptr::null_mut(),
            dst_device: self.buffer,
            dst_array: ptr::null_mut(),
            dst_pitch: self.pitch,
            width_in_bytes: self.row_bytes,
            height: self.rows,
        };
        // SAFETY: le tableau et le tampon font tous deux `rows` lignes d'au moins `row_bytes` octets.
        check(unsafe { (self.functions.memcpy_2d)(&copy) }, "cuMemcpy2D")
    }

    fn with_context<R>(&mut self, call: impl FnOnce(&mut Self) -> Result<R, MediaError>) -> Result<R, MediaError> {
        // SAFETY: `context` est valide jusqu'au Drop ; il est retiré du fil juste après l'appel.
        check(unsafe { (self.functions.ctx_push)(self.context) }, "cuCtxPushCurrent")?;
        let result = call(self);
        let mut popped = ptr::null_mut();
        // SAFETY: retire le contexte activé ci-dessus.
        check(unsafe { (self.functions.ctx_pop)(&mut popped) }, "cuCtxPopCurrent")?;
        result
    }
}

fn create_context(functions: &Functions, adapter: &IDXGIAdapter) -> Result<CuContext, MediaError> {
    // SAFETY: cuInit n'a pas d'autre précondition que d'être appelé avant le reste de l'API.
    check(unsafe { (functions.init)(0) }, "cuInit")?;
    let mut device: CuDevice = 0;
    // SAFETY: `adapter` est un IDXGIAdapter valide pendant l'appel.
    check(unsafe { (functions.d3d11_get_device)(&mut device, adapter.as_raw()) }, "cuD3D11GetDevice")?;
    let mut context = ptr::null_mut();
    // SAFETY: `device` vient de cuD3D11GetDevice ; le contexte est détruit dans le Drop de CudaInterop.
    check(unsafe { (functions.ctx_create)(&mut context, CU_CTX_SCHED_BLOCKING_SYNC, device) }, "cuCtxCreate")?;
    let mut popped = ptr::null_mut();
    // SAFETY: cuCtxCreate active le contexte sur ce fil ; il est retiré pour rester libre de tout fil.
    check(unsafe { (functions.ctx_pop)(&mut popped) }, "cuCtxPopCurrent")?;
    Ok(context)
}

impl Drop for CudaInterop {
    fn drop(&mut self) {
        let released = self.with_context(|this| {
            if !this.texture.is_null() {
                // SAFETY: enregistrée dans `register`, plus projetée.
                check(unsafe { (this.functions.unregister)(this.texture) }, "cuGraphicsUnregisterResource")?;
            }
            if this.buffer != 0 {
                // SAFETY: alloué dans `register` ; NVENC l'a désenregistré avant (voir l'ordre des champs de la capture).
                check(unsafe { (this.functions.mem_free)(this.buffer) }, "cuMemFree")?;
            }
            Ok(())
        });
        if let Err(error) = released {
            log::warn!("Cannot release CUDA resources: {error}");
        }
        // SAFETY: plus rien n'utilise le contexte.
        if let Err(error) = check(unsafe { (self.functions.ctx_destroy)(self.context) }, "cuCtxDestroy") {
            log::warn!("Cannot release CUDA resources: {error}");
        }
    }
}
