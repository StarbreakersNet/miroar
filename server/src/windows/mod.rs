//! Capture DXGI, encodage NVENC et son WASAPI, sous Windows.

mod audio;

use miroar_protocol::video::VideoFormat;

use crate::media::{AudioStream, MediaBackend, MediaError, VideoStream};

pub struct WindowsBackend {
    display: u32,
}

impl WindowsBackend {
    pub fn new(display: u32) -> Self {
        Self { display }
    }
}

impl MediaBackend for WindowsBackend {
    fn open_video(&self, _requested: &VideoFormat) -> Result<Box<dyn VideoStream>, MediaError> {
        Err(MediaError::Capture(format!("écran {} : capture pas encore disponible", self.display)))
    }

    fn open_audio(&self) -> Result<Box<dyn AudioStream>, MediaError> {
        audio::open_loopback()
    }
}
