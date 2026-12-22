//! Measures the black sides of the desktop on the GPU, for [`crate::side_bars`]: a light compute pass
//! (see `side_scan.hlsl`), run after the frame has left for the encoder and read back without waiting.

use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_UNORDERED_ACCESS, D3D11_BUFFER_DESC, D3D11_BUFFER_UAV, D3D11_CPU_ACCESS_READ,
    D3D11_MAP_FLAG_DO_NOT_WAIT, D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE, D3D11_UAV_DIMENSION_BUFFER,
    D3D11_UNORDERED_ACCESS_VIEW_DESC, D3D11_UNORDERED_ACCESS_VIEW_DESC_0, D3D11_USAGE_DEFAULT, D3D11_USAGE_STAGING,
    ID3D11Buffer, ID3D11ComputeShader, ID3D11Device, ID3D11DeviceContext, ID3D11ShaderResourceView,
    ID3D11UnorderedAccessView,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_R32_UINT;
use windows::Win32::Graphics::Dxgi::DXGI_ERROR_WAS_STILL_DRAWING;
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONULL, MonitorFromWindow};
use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
use windows::core::s;

use super::d3d::{Gpu, capture_error};
use super::shader::{self, empty};
use crate::media::MediaError;
use crate::side_bars::{BANDS, ScanPace, SideScan};

const SHADER: shader::Source = shader::Source { file: s!("side_scan.hlsl"), code: include_str!("side_scan.hlsl") };
/// The shader's constants of the same names.
const GROUP_WIDTH: u32 = 64;
const ROW_STEP: u32 = 4;
const SLOW_INTERVAL: Duration = Duration::from_millis(100);
/// Half of what the first level of 8-bit sRGB is worth.
const BLACK_SDR: f32 = 0.5 / 255.0;
/// 0.05 nit in scRGB, where 1.0 is 80 nits.
const BLACK_LINEAR: f32 = 0.05 / 80.0;
const DISTANCES: usize = 2 * BANDS;

/// side_scan.hlsl's `cbuffer Params`.
#[repr(C)]
struct Constants {
    size: [u32; 2],
    black: f32,
    bands: u32,
}

pub struct SideScanner {
    context: ID3D11DeviceContext,
    shader: ID3D11ComputeShader,
    constants: ID3D11Buffer,
    distances: ID3D11Buffer,
    view: ID3D11UnorderedAccessView,
    readback: ID3D11Buffer,
    /// The desktop's size, and the width of the stream made from it.
    size: (u32, u32),
    stream_width: u32,
    /// HMONITOR of the captured display.
    monitor: isize,
    is_reading: bool,
    /// The desktop changed since the last scan.
    is_outdated: bool,
    scanned_at: Option<Instant>,
}

impl SideScanner {
    pub fn new(gpu: &Gpu, size: (u32, u32), stream_width: u32, is_linear: bool) -> Result<Self, MediaError> {
        // SAFETY: `output` is valid.
        let monitor = unsafe { gpu.output.GetDesc() }.map_err(capture_error("GetDesc"))?.Monitor;
        let distances = shader::create_buffer(&gpu.device, &distances_desc())?;
        let scanner = Self {
            context: gpu.context.clone(),
            shader: shader::compile(&gpu.device, &SHADER, s!("main"))?,
            constants: shader::constant_buffer::<Constants>(&gpu.device)?,
            view: distances_view(&gpu.device, &distances)?,
            distances,
            readback: shader::create_buffer(&gpu.device, &readback_desc())?,
            size,
            stream_width,
            monitor: monitor.0 as isize,
            is_reading: false,
            is_outdated: false,
            scanned_at: None,
        };
        let black = if is_linear { BLACK_LINEAR } else { BLACK_SDR };
        let values = Constants { size: [size.0, size.1], black, bands: BANDS as u32 };
        // SAFETY: `values` matches `cbuffer Params`, read during the call.
        unsafe {
            scanner.context.UpdateSubresource(&scanner.constants, 0, None, (&raw const values).cast(), 0, 0);
        }
        Ok(scanner)
    }

    pub fn desktop_changed(&mut self) {
        self.is_outdated = true;
    }

    /// A result, or a desktop not scanned yet, is worth asking again soon even if nothing moves.
    /// Always `false` for a client that never asks for a scan.
    pub fn is_busy(&self) -> bool {
        self.scanned_at.is_some() && (self.is_reading || self.is_outdated)
    }

    /// Starts a scan of `desktop` if it changed and `pace` allows it.
    pub fn scan_if_due(&mut self, desktop: &ID3D11ShaderResourceView, pace: ScanPace) {
        let is_due = pace == ScanPace::EveryFrame || self.scanned_at.is_none_or(|last| last.elapsed() >= SLOW_INTERVAL);
        if self.is_outdated && !self.is_reading && is_due {
            self.scan(desktop);
            self.is_outdated = false;
            self.is_reading = true;
            self.scanned_at = Some(Instant::now());
        }
    }

    fn scan(&self, desktop: &ID3D11ShaderResourceView) {
        let context = &self.context;
        let (width, height) = self.size;
        // SAFETY: all bound resources live during the calls, and `readback` has the size of `distances`.
        unsafe {
            context.ClearUnorderedAccessViewUint(&self.view, &[u32::MAX; 4]);
            context.CSSetShader(&self.shader, None);
            context.CSSetConstantBuffers(0, Some(&[Some(self.constants.clone())]));
            context.CSSetShaderResources(0, Some(&[Some(desktop.clone())]));
            context.CSSetUnorderedAccessViews(0, 1, Some(&Some(self.view.clone())), None);
            context.Dispatch(width.div_ceil(GROUP_WIDTH), height.div_ceil(ROW_STEP), 1);
            context.CSSetUnorderedAccessViews(0, 1, Some(&None), None);
            context.CSSetShaderResources(0, Some(&[None]));
            context.CopyResource(&self.readback, &self.distances);
            context.Flush();
        }
    }

    /// The scan's result once the GPU is done, `None` until then.
    pub fn take(&mut self) -> Result<Option<SideScan>, MediaError> {
        if !self.is_reading {
            return Ok(None);
        }
        let Some(distances) = self.read()? else {
            return Ok(None);
        };
        self.is_reading = false;
        let (left, right) = distances.split_at(BANDS);
        let to_stream = |distances: &[u32]| std::array::from_fn(|band| self.stream_pixels(distances[band]));
        Ok(Some(SideScan { left: to_stream(left), right: to_stream(right), window: self.foreground() }))
    }

    fn read(&self) -> Result<Option<[u32; DISTANCES]>, MediaError> {
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        let flags = D3D11_MAP_FLAG_DO_NOT_WAIT.0 as u32;
        // SAFETY: a staging buffer readable by the CPU; unmapped below.
        match unsafe { self.context.Map(&self.readback, 0, D3D11_MAP_READ, flags, Some(&mut mapped)) } {
            Err(error) if error.code() == DXGI_ERROR_WAS_STILL_DRAWING => return Ok(None),
            result => result.map_err(capture_error("Map"))?,
        }
        // SAFETY: the mapped buffer holds `DISTANCES` aligned u32, until Unmap.
        let distances = unsafe { mapped.pData.cast::<[u32; DISTANCES]>().read() };
        // SAFETY: mapped above.
        unsafe { self.context.Unmap(&self.readback, 0) };
        Ok(Some(distances))
    }

    fn stream_pixels(&self, distance: u32) -> u32 {
        let scaled = u64::from(distance) * u64::from(self.stream_width) / u64::from(self.size.0);
        u32::try_from(scaled).unwrap_or(u32::MAX)
    }

    /// The window in front, unless it is on another display.
    fn foreground(&self) -> Option<u64> {
        // SAFETY: no precondition; a window closed meanwhile is on no monitor.
        let (window, monitor) = unsafe {
            let window = GetForegroundWindow();
            (window, MonitorFromWindow(window, MONITOR_DEFAULTTONULL))
        };
        (monitor.0 as isize == self.monitor).then_some(window.0 as u64)
    }
}

fn distances_desc() -> D3D11_BUFFER_DESC {
    D3D11_BUFFER_DESC {
        ByteWidth: size_of::<[u32; DISTANCES]>() as u32,
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: D3D11_BIND_UNORDERED_ACCESS.0 as u32,
        ..Default::default()
    }
}

fn readback_desc() -> D3D11_BUFFER_DESC {
    D3D11_BUFFER_DESC {
        Usage: D3D11_USAGE_STAGING,
        BindFlags: 0,
        CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
        ..distances_desc()
    }
}

fn distances_view(device: &ID3D11Device, distances: &ID3D11Buffer) -> Result<ID3D11UnorderedAccessView, MediaError> {
    let desc = D3D11_UNORDERED_ACCESS_VIEW_DESC {
        Format: DXGI_FORMAT_R32_UINT,
        ViewDimension: D3D11_UAV_DIMENSION_BUFFER,
        Anonymous: D3D11_UNORDERED_ACCESS_VIEW_DESC_0 {
            Buffer: D3D11_BUFFER_UAV { FirstElement: 0, NumElements: DISTANCES as u32, Flags: 0 },
        },
    };
    let mut view = None;
    // SAFETY: the buffer has D3D11_BIND_UNORDERED_ACCESS and holds `DISTANCES` R32_UINT elements.
    unsafe { device.CreateUnorderedAccessView(distances, Some(&desc), Some(&mut view)) }
        .map_err(capture_error("CreateUnorderedAccessView (sides)"))?;
    view.ok_or_else(|| empty("CreateUnorderedAccessView (sides)"))
}
