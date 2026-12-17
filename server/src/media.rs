//! What a system provides to the server: a stream of encoded frames, a stream of audio.

use std::fmt;
use std::time::Duration;

use std::sync::Arc;

use miroar_protocol::audio::AudioFormat;
use miroar_protocol::video::{SourceColor, VideoFormat};

use crate::config::ServerConfig;
use crate::test_pattern::TestPatternBackend;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MediaError {
    /// Capture impossible (display missing, access denied, locked session…).
    Capture(String),
    /// Encoder missing or format refused.
    Encoder(String),
    Audio(String),
}

impl fmt::Display for MediaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Capture(detail) => write!(f, "capture: {detail}"),
            Self::Encoder(detail) => write!(f, "encoder: {detail}"),
            Self::Audio(detail) => write!(f, "audio: {detail}"),
        }
    }
}

impl std::error::Error for MediaError {}

pub struct EncodedFrame<'a> {
    pub data: &'a [u8],
    pub is_keyframe: bool,
    /// Server clock (`miroar_protocol::now_us`), at capture time.
    pub capture_time_us: u64,
    /// Average QP reported by the encoder: the lower, the more faithful the frame.
    pub qp: Option<u32>,
}

/// Capture and encoding of a display, together: on Windows, the captured texture goes to NVENC as is.
pub trait VideoStream: Send {
    /// The format actually produced: the resolution is the captured display's.
    fn format(&self) -> VideoFormat;

    fn source_color(&self) -> Option<SourceColor> {
        None
    }

    /// The next frame, or `None` if the display did not change during `timeout`.
    fn next_frame(&mut self, timeout: Duration, force_keyframe: bool) -> Result<Option<EncodedFrame<'_>>, MediaError>;

    /// Frames composed by the system on the display since the last call, encoded or not.
    fn take_screen_frames(&mut self) -> Option<u32> {
        None
    }

    /// Capture and encoding go ahead of other programs on the GPU.
    fn has_gpu_priority(&self) -> bool {
        false
    }
}

pub trait AudioStream: Send {
    fn format(&self) -> AudioFormat;

    /// Fills `out` with one packet (`AudioFormat::samples_per_packet` interleaved samples);
    /// returns the capture time, or `None` if nothing came during `timeout`.
    fn next_packet(&mut self, out: &mut Vec<i16>, timeout: Duration) -> Result<Option<u64>, MediaError>;
}

pub trait MediaBackend: Send + Sync {
    /// `requested`: what the client asks for, already brought within its capabilities; the actual
    /// resolution stays the display's.
    fn open_video(&self, requested: &VideoFormat) -> Result<Box<dyn VideoStream>, MediaError>;

    fn open_audio(&self) -> Result<Box<dyn AudioStream>, MediaError>;
}

/// The capture of the display chosen in the settings, or the test pattern.
pub fn backend_for(config: &ServerConfig) -> Result<Arc<dyn MediaBackend>, String> {
    if config.test_pattern {
        log::warn!("Test pattern mode: no display capture, no NVENC");
        return Ok(Arc::new(TestPatternBackend::default()));
    }
    platform_backend(config)
}

#[cfg(windows)]
fn platform_backend(config: &ServerConfig) -> Result<Arc<dyn MediaBackend>, String> {
    Ok(Arc::new(crate::windows::WindowsBackend::new(config.display)))
}

#[cfg(not(windows))]
fn platform_backend(_config: &ServerConfig) -> Result<Arc<dyn MediaBackend>, String> {
    Err("display capture is only available on Windows: use the test pattern".to_owned())
}
