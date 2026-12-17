//! The host's displays: listed for the client, then found again by their id to capture one.
//!
//! DXGI lists outputs GPU by GPU, and Windows names each one `\\.\DISPLAYn`: both can change when
//! displays are plugged or rearranged. The id is the monitor's device path from DisplayConfig, which
//! stays; the GDI name is the fallback when DisplayConfig does not answer.

use std::collections::HashMap;

use miroar_protocol::video::{HostDisplay, Resolution};
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIAdapter1, IDXGIFactory1, IDXGIOutput1};
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext};
use windows::core::Interface;

use super::d3d::{self, capture_error};
use super::display;
use crate::media::MediaError;

pub struct Output {
    pub adapter: IDXGIAdapter1,
    pub output: IDXGIOutput1,
    pub display: HostDisplay,
}

struct Target {
    id: String,
    name: String,
    refresh_hz: Option<u16>,
}

pub fn list() -> Vec<HostDisplay> {
    match all() {
        Ok(outputs) => outputs.into_iter().map(|output| output.display).collect(),
        Err(error) => {
            log::warn!("Cannot list the host's displays: {error}");
            Vec::new()
        }
    }
}

/// `wanted`: a [`HostDisplay::id`]; when absent or unplugged, the display at `fallback` in DXGI order,
/// then the first one.
pub fn find(wanted: Option<&str>, fallback: u32) -> Result<Output, MediaError> {
    let mut outputs = all()?;
    if outputs.is_empty() {
        return Err(MediaError::Capture("no display connected".to_owned()));
    }
    let position = match wanted.and_then(|id| outputs.iter().position(|output| output.display.id == id)) {
        Some(position) => position,
        None => {
            if let Some(id) = wanted {
                log::warn!("Display {id:?} is not connected, capturing the host's default display");
            }
            usize::try_from(fallback).ok().filter(|&index| index < outputs.len()).unwrap_or(0)
        }
    };
    Ok(outputs.swap_remove(position))
}

fn all() -> Result<Vec<Output>, MediaError> {
    // SAFETY: no precondition; the previous context is restored below.
    let previous = unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let outputs = enumerate();
    if !previous.is_invalid() {
        // SAFETY: a context returned by the previous call.
        unsafe { SetThreadDpiAwarenessContext(previous) };
    }
    outputs
}

/// Desktop coordinates are in physical pixels only for a thread aware of each monitor's DPI.
fn enumerate() -> Result<Vec<Output>, MediaError> {
    // SAFETY: no precondition.
    let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1() }.map_err(capture_error("CreateDXGIFactory1"))?;
    let targets = targets();
    let mut outputs = Vec::new();
    // SAFETY: enumerations stop at the first error (DXGI_ERROR_NOT_FOUND at the end of the list).
    for adapter in (0..).map_while(|index| unsafe { factory.EnumAdapters1(index) }.ok()) {
        // SAFETY: `adapter` is valid.
        let vendor_id = unsafe { adapter.GetDesc1() }.map_err(capture_error("GetDesc1"))?.VendorId;
        // SAFETY: same, over the GPU's outputs.
        for output in (0..).map_while(|index| unsafe { adapter.EnumOutputs(index) }.ok()) {
            let output: IDXGIOutput1 = output.cast().map_err(capture_error("IDXGIOutput1"))?;
            let display = describe(&output, &targets, d3d::can_stream(vendor_id))?;
            outputs.push(Output { adapter: adapter.clone(), output, display });
        }
    }
    Ok(outputs)
}

fn describe(
    output: &IDXGIOutput1,
    targets: &HashMap<[u16; 32], Target>,
    can_stream: bool,
) -> Result<HostDisplay, MediaError> {
    // SAFETY: `output` is valid.
    let desc = unsafe { output.GetDesc() }.map_err(capture_error("GetDesc"))?;
    let bounds = desc.DesktopCoordinates;
    let target = targets.get(&desc.DeviceName);
    Ok(HostDisplay {
        id: target.map_or_else(|| wide(&desc.DeviceName), |target| target.id.clone()),
        name: target.map(|target| target.name.clone()).unwrap_or_default(),
        resolution: Resolution {
            width: bounds.right.abs_diff(bounds.left),
            height: bounds.bottom.abs_diff(bounds.top),
        },
        refresh_hz: target.and_then(|target| target.refresh_hz),
        is_primary: bounds.left == 0 && bounds.top == 0,
        is_hdr: display::query(output).is_hdr,
        can_stream,
    })
}

/// Monitors of the active paths, by GDI name of their source.
fn targets() -> HashMap<[u16; 32], Target> {
    let Some(paths) = display::active_paths() else {
        return HashMap::new();
    };
    paths
        .iter()
        .filter_map(|path| {
            let source = display::source_name(path)?;
            let target = display::target_name(path)?;
            let rate = path.targetInfo.refreshRate;
            let refresh_hz = (rate.Denominator != 0)
                .then(|| (f64::from(rate.Numerator) / f64::from(rate.Denominator)).round())
                .and_then(|hz| u16::try_from(hz as u32).ok());
            let id = wide(&target.monitorDevicePath);
            Some((source, Target { id, name: wide(&target.monitorFriendlyDeviceName), refresh_hz }))
        })
        .filter(|(_, target)| !target.id.is_empty())
        .collect()
}

fn wide(text: &[u16]) -> String {
    let end = text.iter().position(|&unit| unit == 0).unwrap_or(text.len());
    String::from_utf16_lossy(&text[..end])
}
