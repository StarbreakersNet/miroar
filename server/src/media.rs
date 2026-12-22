//! What a system provides to the server: a stream of encoded frames, a stream of audio.

use std::fmt;
use std::time::Duration;

use std::sync::Arc;

use miroar_protocol::audio::AudioFormat;
use miroar_protocol::desktop_tuning::DesktopTuning;
use miroar_protocol::layout::Layout;
use miroar_protocol::video::{EncoderInfo, FormatLimit, HostDisplay, SourceColor, VideoFormat};

use crate::config::ServerConfig;
use crate::recovery::Recovery;
use crate::side_bars::{ScanPace, SideScan};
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
    /// Answers [`Recovery::Invalidate`]: references none of the invalidated frames.
    pub is_recovery: bool,
    /// Server clock (`miroar_protocol::now_us`), when the host showed the image (or at capture
    /// time, when the system does not say).
    pub capture_time_us: u64,
    /// Average QP reported by the encoder: the lower, the more faithful the frame.
    pub qp: Option<u32>,
    /// Where the windows are in this frame, after [`VideoStream::hide_desktop`]; `None` when they are not
    /// known, for the client to show the whole picture.
    pub layout: Option<&'a Layout>,
}

/// Capture and encoding of a display, together: on Windows, the captured texture goes to NVENC as is.
pub trait VideoStream: Send {
    /// The format actually produced: the captured display's resolution, reduced if requested.
    fn format(&self) -> VideoFormat;

    fn source_color(&self) -> Option<SourceColor> {
        None
    }

    /// [`HostDisplay::id`] of the captured display.
    fn display_id(&self) -> Option<String> {
        None
    }

    /// The next frame, or `None` if the display did not change during `timeout`.
    fn next_frame(&mut self, timeout: Duration, recovery: Recovery) -> Result<Option<EncodedFrame<'_>>, MediaError>;

    /// Whether the encoder answers [`Recovery::Invalidate`] without a keyframe.
    fn can_invalidate_frames(&self) -> bool {
        false
    }

    /// Frames composed by the system on the display since the last call, encoded or not.
    fn take_screen_frames(&mut self) -> Option<u32> {
        None
    }

    /// Whether [`Self::scan_sides`] measures anything.
    fn can_scan_sides(&self) -> bool {
        false
    }

    /// The last measure of the picture's black sides, once each, and the pace of the next ones.
    /// The mouse pointer does not count.
    fn scan_sides(&mut self, _pace: ScanPace) -> Option<SideScan> {
        None
    }

    /// Whether [`Self::hide_desktop`] has any effect.
    fn can_hide_desktop(&self) -> bool {
        false
    }

    /// Until `None`, frames come with their layout, even when only the windows moved.
    fn hide_desktop(&mut self, _tuning: Option<DesktopTuning>) {}

    /// Capture and encoding go ahead of other programs on the GPU.
    fn has_gpu_priority(&self) -> bool {
        false
    }

    fn encoder(&self) -> Option<EncoderInfo> {
        None
    }

    /// What the host lowered in the requested format (encoder, display), and why.
    fn limits(&self) -> Vec<FormatLimit> {
        Vec::new()
    }
}

pub trait AudioStream: Send {
    fn format(&self) -> AudioFormat;

    /// Fills `out` with one packet (`AudioFormat::samples_per_packet` interleaved samples);
    /// returns the capture time, or `None` if nothing came during `timeout`.
    fn next_packet(&mut self, out: &mut Vec<i16>, timeout: Duration) -> Result<Option<u64>, MediaError>;
}

pub trait MediaBackend: Send + Sync {
    /// The displays that could be captured, in the system's order.
    fn displays(&self) -> Vec<HostDisplay> {
        Vec::new()
    }

    /// `requested`: what the client asks for, already brought within its capabilities; its
    /// resolution is a limit: the display's is reduced to fit in it, never enlarged. `display`: a [`HostDisplay::id`], the default display otherwise.
    fn open_video(&self, requested: &VideoFormat, display: Option<&str>) -> Result<Box<dyn VideoStream>, MediaError>;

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
