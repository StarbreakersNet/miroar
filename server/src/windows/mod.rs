//! DXGI capture, NVENC (AMF and Quick Sync: experimental) encoding and WASAPI audio, on Windows.

mod amf;
mod audio;
pub mod boot;
mod capture;
mod color;
mod convert;
mod cuda;
mod cursor;
mod d3d;
pub mod desktop;
mod display;
mod displays;
mod dll;
pub mod dpapi;
pub mod network;
mod nvenc;
#[allow(
    clippy::all,
    non_camel_case_types,
    non_snake_case,
    non_upper_case_globals,
    unsafe_op_in_unsafe_fn,
    dead_code,
    unused_imports
)]
#[allow(clippy::undocumented_unsafe_blocks, reason = "liaisons produites par bindgen")]
mod nvenc_sys;
pub mod priority;
mod qpc;
mod qsv;
mod shader;
mod side_scan;
mod surfaces;
mod video;
#[allow(
    clippy::all,
    non_camel_case_types,
    non_snake_case,
    non_upper_case_globals,
    unsafe_op_in_unsafe_fn,
    dead_code,
    unused_imports
)]
#[allow(clippy::undocumented_unsafe_blocks, reason = "bindgen output")]
mod vpl_sys;
mod window_list;

use miroar_protocol::video::{HostDisplay, VideoFormat};

use crate::media::{AudioStream, MediaBackend, MediaError, VideoStream};

pub struct WindowsBackend {
    /// Index of the default display, in DXGI order.
    default_display: u32,
}

impl WindowsBackend {
    pub fn new(default_display: u32) -> Self {
        priority::disable_power_throttling();
        Self { default_display }
    }
}

impl MediaBackend for WindowsBackend {
    fn displays(&self) -> Vec<HostDisplay> {
        displays::list()
    }

    fn open_video(&self, requested: &VideoFormat, display: Option<&str>) -> Result<Box<dyn VideoStream>, MediaError> {
        Ok(Box::new(video::WindowsVideo::open(display, self.default_display, requested)?))
    }

    fn open_audio(&self) -> Result<Box<dyn AudioStream>, MediaError> {
        audio::open_loopback()
    }
}
