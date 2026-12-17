//! Choice of the captured display, and D3D11 device on the GPU that drives it.

use windows::Win32::Foundation::{HANDLE, HMODULE};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_UNKNOWN, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext,
    ID3D11Multithread,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, DXGI_ADAPTER_DESC1, IDXGIAdapter, IDXGIAdapter1, IDXGIDevice, IDXGIFactory1, IDXGIOutput1,
};
use windows::Win32::System::Threading::GetCurrentProcess;
use windows::core::Interface;

use super::dll::Library;

use crate::media::MediaError;

const NVIDIA_VENDOR_ID: u32 = 0x10DE;
const AMD_VENDOR_ID: u32 = 0x1002;
const INTEL_VENDOR_ID: u32 = 0x8086;
/// Highest GPU priority: capture keeps its pace when a game takes the whole GPU.
const GPU_THREAD_PRIORITY: i32 = 7;
/// D3DKMT_SCHEDULINGPRIORITYCLASS_HIGH. Not REALTIME: with the NVIDIA driver, NVENC can freeze there
/// for good (HAGS, DX12 games, nearly full video memory), as Sunshine and OBS found out.
const GPU_PRIORITY_CLASS_HIGH: i32 = 4;

type SetProcessSchedulingPriorityClass = unsafe extern "system" fn(HANDLE, i32) -> i32;

/// Maker of the GPU driving the captured display: it decides the encoder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Vendor {
    Nvidia,
    Amd,
    Intel,
    Other(u32),
}

impl Vendor {
    fn of(vendor_id: u32) -> Self {
        match vendor_id {
            NVIDIA_VENDOR_ID => Self::Nvidia,
            AMD_VENDOR_ID => Self::Amd,
            INTEL_VENDOR_ID => Self::Intel,
            other => Self::Other(other),
        }
    }
}

pub struct Gpu {
    pub adapter: IDXGIAdapter,
    pub vendor: Vendor,
    /// As Windows names it, for the logs and the client.
    pub name: String,
    /// PCI device ID.
    pub device_id: u32,
    /// Rank of this GPU among those of the same maker, in DXGI order.
    pub vendor_index: u32,
    pub output: IDXGIOutput1,
    pub device: ID3D11Device,
    pub context: ID3D11DeviceContext,
    /// Miroar's work goes ahead of other programs' on the GPU.
    pub has_priority: bool,
}

pub fn capture_error(call: &'static str) -> impl Fn(windows::core::Error) -> MediaError {
    move |error| MediaError::Capture(format!("{call}: {error}"))
}

/// `display`: index of the display, across all GPUs, in DXGI order.
pub fn open(display: u32) -> Result<Gpu, MediaError> {
    // SAFETY: no precondition.
    let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1() }.map_err(capture_error("CreateDXGIFactory1"))?;
    let found = find_output(&factory, display)?;
    let desc = found.desc;
    let name = String::from_utf16_lossy(&desc.Description).trim_end_matches('\0').to_owned();
    let adapter: IDXGIAdapter = found.adapter.cast().map_err(capture_error("IDXGIAdapter"))?;
    let (device, context) = create_device(&adapter)?;
    let has_priority = raise_priority(&device);
    log::info!("Capturing display {display} on {name:?}");
    Ok(Gpu {
        adapter,
        vendor: Vendor::of(desc.VendorId),
        name,
        device_id: desc.DeviceId,
        vendor_index: found.vendor_index,
        output: found.output,
        device,
        context,
        has_priority,
    })
}

struct FoundOutput {
    adapter: IDXGIAdapter1,
    desc: DXGI_ADAPTER_DESC1,
    vendor_index: u32,
    output: IDXGIOutput1,
}

fn find_output(factory: &IDXGIFactory1, display: u32) -> Result<FoundOutput, MediaError> {
    let mut count = 0;
    let mut vendors = Vec::new();
    // SAFETY: enumerations stop at the first error (DXGI_ERROR_NOT_FOUND at the end of the list).
    for adapter in (0..).map_while(|index| unsafe { factory.EnumAdapters1(index) }.ok()) {
        // SAFETY: `adapter` is valid.
        let desc = unsafe { adapter.GetDesc1() }.map_err(capture_error("GetDesc1"))?;
        let vendor_index = vendors.iter().filter(|&&vendor| vendor == desc.VendorId).count() as u32;
        vendors.push(desc.VendorId);
        // SAFETY: same, over the GPU's outputs.
        for output in (0..).map_while(|index| unsafe { adapter.EnumOutputs(index) }.ok()) {
            if count == display {
                let output = output.cast().map_err(capture_error("IDXGIOutput1"))?;
                return Ok(FoundOutput { adapter, desc, vendor_index, output });
            }
            count += 1;
        }
    }
    Err(MediaError::Capture(format!("display {display} not found: {count} display(s) connected")))
}

fn create_device(adapter: &IDXGIAdapter) -> Result<(ID3D11Device, ID3D11DeviceContext), MediaError> {
    let (mut device, mut context) = (None, None);
    // SAFETY: `adapter` is valid, the output pointers live during the call.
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
        _ => Err(MediaError::Capture("D3D11CreateDevice: no device returned".to_owned())),
    }
}

/// AMF and Quick Sync use the device from their own threads too: D3D11 then serializes the calls.
pub fn protect_multithread(device: &ID3D11Device) -> Result<(), MediaError> {
    let multithread: ID3D11Multithread = device.cast().map_err(capture_error("ID3D11Multithread"))?;
    // SAFETY: valid interface of the device; protection only adds a lock around each call. The
    // result is the previous state.
    let _ = unsafe { multithread.SetMultithreadProtected(true) };
    Ok(())
}

/// Without priority, a game that takes the whole GPU makes each frame's conversion and copy
/// wait behind its own work, and the stream's frame rate drops.
fn raise_priority(device: &ID3D11Device) -> bool {
    let process = raise_process_priority();
    match &process {
        Ok(()) => log::info!("High GPU priority granted to the host"),
        Err(error) => log::warn!("High GPU priority refused, games may slow the stream down: {error}"),
    }
    let thread = device
        .cast::<IDXGIDevice>()
        // SAFETY: `dxgi` is the device's DXGI interface, valid.
        .and_then(|dxgi| unsafe { dxgi.SetGPUThreadPriority(GPU_THREAD_PRIORITY) });
    if let Err(error) = thread {
        log::info!("GPU thread priority unchanged (run the host as administrator to raise it): {error}");
    }
    process.is_ok()
}

fn raise_process_priority() -> Result<(), String> {
    let gdi = Library::load("gdi32.dll")?;
    // SAFETY: signature of D3DKMTSetProcessSchedulingPriorityClass in d3dkmthk.h (NTSTATUS = i32).
    let set: SetProcessSchedulingPriorityClass = unsafe { gdi.symbol("D3DKMTSetProcessSchedulingPriorityClass\0")? };
    // SAFETY: pseudo-handle of the current process, value taken from D3DKMT_SCHEDULINGPRIORITYCLASS.
    let status = unsafe { set(GetCurrentProcess(), GPU_PRIORITY_CLASS_HIGH) };
    if status == 0 { Ok(()) } else { Err(format!("NTSTATUS {status:#010x}")) }
}
