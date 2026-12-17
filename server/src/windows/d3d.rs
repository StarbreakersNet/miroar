//! Choix de l'écran capturé et périphérique D3D11 sur la carte qui l'affiche.

use windows::Win32::Foundation::{HANDLE, HMODULE};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_UNKNOWN, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, IDXGIAdapter, IDXGIAdapter1, IDXGIDevice, IDXGIFactory1, IDXGIOutput1,
};
use windows::Win32::System::Threading::GetCurrentProcess;
use windows::core::Interface;

use super::dll::Library;

use crate::media::MediaError;

const NVIDIA_VENDOR_ID: u32 = 0x10DE;
/// Priorité GPU la plus haute : la capture garde son rythme quand un jeu occupe toute la carte.
const GPU_THREAD_PRIORITY: i32 = 7;
/// D3DKMT_SCHEDULINGPRIORITYCLASS_HIGH. Pas REALTIME : avec le pilote NVIDIA, NVENC peut s'y figer
/// pour de bon (HAGS, jeux DX12, mémoire vidéo presque pleine), comme l'ont constaté Sunshine et OBS.
const GPU_PRIORITY_CLASS_HIGH: i32 = 4;

type SetProcessSchedulingPriorityClass = unsafe extern "system" fn(HANDLE, i32) -> i32;

pub struct Gpu {
    pub adapter: IDXGIAdapter,
    pub output: IDXGIOutput1,
    pub device: ID3D11Device,
    pub context: ID3D11DeviceContext,
    /// Le travail de Miroar passe devant celui des autres programmes sur la carte.
    pub has_priority: bool,
}

pub fn capture_error(call: &'static str) -> impl Fn(windows::core::Error) -> MediaError {
    move |error| MediaError::Capture(format!("{call} : {error}"))
}

/// `display` : index de l'écran, toutes cartes confondues, dans l'ordre de DXGI.
pub fn open(display: u32) -> Result<Gpu, MediaError> {
    // SAFETY: aucune précondition.
    let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1() }.map_err(capture_error("CreateDXGIFactory1"))?;
    let (adapter, output) = find_output(&factory, display)?;
    // SAFETY: `adapter` est valide.
    let desc = unsafe { adapter.GetDesc1() }.map_err(capture_error("GetDesc1"))?;
    let name = String::from_utf16_lossy(&desc.Description).trim_end_matches('\0').to_owned();
    if desc.VendorId != NVIDIA_VENDOR_ID {
        return Err(MediaError::Encoder(format!(
            "l'écran {display} est branché sur {name:?}, pas sur une carte NVIDIA"
        )));
    }
    let adapter: IDXGIAdapter = adapter.cast().map_err(capture_error("IDXGIAdapter"))?;
    let (device, context) = create_device(&adapter)?;
    let has_priority = raise_priority(&device);
    log::info!("capture de l'écran {display} sur {name:?}");
    Ok(Gpu { adapter, output, device, context, has_priority })
}

fn find_output(factory: &IDXGIFactory1, display: u32) -> Result<(IDXGIAdapter1, IDXGIOutput1), MediaError> {
    let mut count = 0;
    // SAFETY: les énumérations s'arrêtent à la première erreur (DXGI_ERROR_NOT_FOUND en fin de liste).
    for adapter in (0..).map_while(|index| unsafe { factory.EnumAdapters1(index) }.ok()) {
        // SAFETY: idem, sur les sorties de la carte.
        for output in (0..).map_while(|index| unsafe { adapter.EnumOutputs(index) }.ok()) {
            if count == display {
                let output = output.cast().map_err(capture_error("IDXGIOutput1"))?;
                return Ok((adapter, output));
            }
            count += 1;
        }
    }
    Err(MediaError::Capture(format!("écran {display} introuvable : {count} écran(s) branché(s)")))
}

fn create_device(adapter: &IDXGIAdapter) -> Result<(ID3D11Device, ID3D11DeviceContext), MediaError> {
    let (mut device, mut context) = (None, None);
    // SAFETY: `adapter` est valide, les pointeurs de sortie vivent pendant l'appel.
    unsafe {
        D3D11CreateDevice(
            adapter,
            D3D_DRIVER_TYPE_UNKNOWN,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            Some(&[D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0]),
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut context),
        )
    }
    .map_err(capture_error("D3D11CreateDevice"))?;
    match (device, context) {
        (Some(device), Some(context)) => Ok((device, context)),
        _ => Err(MediaError::Capture("D3D11CreateDevice : aucun périphérique rendu".to_owned())),
    }
}

/// Sans priorité, un jeu qui occupe toute la carte fait attendre la conversion et la copie de
/// chaque image derrière les siennes, et la cadence du flux tombe.
fn raise_priority(device: &ID3D11Device) -> bool {
    let process = raise_process_priority();
    match &process {
        Ok(()) => log::info!("priorité GPU haute accordée au serveur"),
        Err(error) => log::warn!("priorité GPU haute refusée, le jeu peut ralentir le flux : {error}"),
    }
    let thread = device
        .cast::<IDXGIDevice>()
        // SAFETY: `dxgi` est l'interface DXGI du périphérique, valide.
        .and_then(|dxgi| unsafe { dxgi.SetGPUThreadPriority(GPU_THREAD_PRIORITY) });
    if let Err(error) = thread {
        log::info!("priorité du fil GPU inchangée (il faut lancer le serveur en administrateur) : {error}");
    }
    process.is_ok()
}

fn raise_process_priority() -> Result<(), String> {
    let gdi = Library::load("gdi32.dll")?;
    // SAFETY: signature de D3DKMTSetProcessSchedulingPriorityClass dans d3dkmthk.h (NTSTATUS = i32).
    let set: SetProcessSchedulingPriorityClass = unsafe { gdi.symbol("D3DKMTSetProcessSchedulingPriorityClass\0")? };
    // SAFETY: pseudo-handle du processus courant, valeur prise dans D3DKMT_SCHEDULINGPRIORITYCLASS.
    let status = unsafe { set(GetCurrentProcess(), GPU_PRIORITY_CLASS_HIGH) };
    if status == 0 { Ok(()) } else { Err(format!("NTSTATUS {status:#010x}")) }
}
