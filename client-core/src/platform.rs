//! What a system provides to the client: showing frames, playing audio.

use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

use miroar_protocol::audio::AudioFormat;
use miroar_protocol::fec::CompleteFrame;
use miroar_protocol::video::{SourceColor, VideoFormat};
use serde::{Deserialize, Serialize};

use crate::stats::{AudioStats, StreamStats};

/// Stream window presentation. `Borderless` places an ultrawide stream
/// (3840 × 1080) on part of the display without a title bar: only the stream is visible.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WindowMode {
    #[default]
    Windowed,
    Borderless,
    Fullscreen,
}

/// Where to place the window on the client's display (outside fullscreen).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WindowPlacement {
    #[default]
    Center,
    TopHalf,
    BottomHalf,
    /// Where the user last left the window; centered the first time.
    Remembered,
}

/// How the picture fills the window when their sizes differ (the window never deforms it unless asked).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Scaling {
    /// As large as possible, whole, with black bars.
    Fit,
    /// Covers the window, edges cut off.
    Fill,
    /// Covers the window, deformed.
    Stretch,
    /// The largest whole multiple of the stream's pixels that fits: sharp pixels.
    #[default]
    Integer,
    /// One stream pixel per screen pixel, edges cut off if it does not fit.
    Native,
}

/// Peak announced to the client system for an HDR stream: the HDR10 default.
pub const DEFAULT_HDR_PEAK_NITS: u16 = 1000;
pub const HDR_PEAK_RANGE_NITS: (u16, u16) = (100, 10000);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowOptions {
    pub mode: WindowMode,
    pub placement: WindowPlacement,
    /// Statistics overlaid in a corner of the stream.
    pub show_stats: bool,
    /// HDR peak announced to the system: up to the client display's peak, the system clips at that
    /// display's own peak; above it, it compresses highlights to fit them.
    #[serde(default = "default_hdr_peak_nits")]
    pub hdr_peak_nits: u16,
    #[serde(default)]
    pub scaling: Scaling,
}

impl WindowOptions {
    pub fn hdr_peak_nits(&self) -> u16 {
        self.hdr_peak_nits.clamp(HDR_PEAK_RANGE_NITS.0, HDR_PEAK_RANGE_NITS.1)
    }
}

impl Default for WindowOptions {
    fn default() -> Self {
        Self {
            mode: WindowMode::default(),
            placement: WindowPlacement::default(),
            show_stats: false,
            hdr_peak_nits: DEFAULT_HDR_PEAK_NITS,
            scaling: Scaling::default(),
        }
    }
}

fn default_hdr_peak_nits() -> u16 {
    DEFAULT_HDR_PEAK_NITS
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OutputError {
    /// The decoder cannot go on without a keyframe (loss, stream start).
    NeedKeyframe,
    /// Format refused by the decoder, window impossible to create…
    Failed(String),
}

impl fmt::Display for OutputError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NeedKeyframe => write!(f, "waiting for a keyframe"),
            Self::Failed(detail) => write!(f, "{detail}"),
        }
    }
}

impl std::error::Error for OutputError {}

/// What the video output did since the last reading.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct OutputCounts {
    pub decoded: u64,
    /// Average decode time.
    pub decode_ms: Option<f64>,
    pub presented: u64,
    /// Maximum refresh rate of the display showing the stream.
    pub display_hz: Option<u32>,
}

/// Decoding and display. Called from the receive thread, which also carries the sound: `submit`
/// returns at once, and may report a decoder failure one frame late.
pub trait VideoOutput: Send {
    fn submit(&mut self, frame: CompleteFrame) -> Result<(), OutputError>;

    /// `None` if the system counts nothing.
    fn take_counts(&mut self) -> Option<OutputCounts> {
        None
    }

    fn show_stats(&mut self, _stats: &StreamStats) {}

    /// The user closed the stream window.
    fn is_closed(&self) -> bool {
        false
    }
}

pub trait AudioOutput: Send {
    /// Interleaved samples, `capture_time_us` on the server clock; `lost_packets`
    /// packets of the same length are missing right before this one.
    fn push(&mut self, samples: &[i16], capture_time_us: u64, lost_packets: u32);

    fn stats(&self) -> Option<AudioStats> {
        None
    }
}

pub trait Platform: Send + Sync {
    /// `color`: the state of the host's display, if known.
    fn create_video(
        &self,
        format: &VideoFormat,
        color: Option<&SourceColor>,
        window: &WindowOptions,
    ) -> Result<Box<dyn VideoOutput>, OutputError>;

    fn create_audio(&self, format: &AudioFormat) -> Result<Box<dyn AudioOutput>, OutputError>;
}

/// Asks the system to run the calling thread ahead of background work, for the stream's threads.
pub fn raise_thread_priority() {
    #[cfg(target_os = "macos")]
    crate::macos::raise_thread_priority();
}

/// Platform without display or audio: counts what it receives. For tests, and wherever
/// no native platform exists yet.
#[derive(Default, Clone)]
pub struct NullPlatform {
    pub frames: Arc<AtomicU64>,
    pub keyframes: Arc<AtomicU64>,
    pub audio_samples: Arc<AtomicUsize>,
    /// Number carried by the last test pattern frame received (its first 8 bytes).
    pub last_pattern_index: Arc<AtomicU64>,
}

struct NullVideo(NullPlatform);

impl VideoOutput for NullVideo {
    fn submit(&mut self, frame: CompleteFrame) -> Result<(), OutputError> {
        self.0.frames.fetch_add(1, Ordering::Relaxed);
        if frame.is_keyframe {
            self.0.keyframes.fetch_add(1, Ordering::Relaxed);
        }
        if let Some(index) = frame.data.first_chunk::<8>() {
            self.0.last_pattern_index.store(u64::from_be_bytes(*index), Ordering::Relaxed);
        }
        Ok(())
    }
}

struct NullAudio(NullPlatform);

impl AudioOutput for NullAudio {
    fn push(&mut self, samples: &[i16], _capture_time_us: u64, _lost_packets: u32) {
        self.0.audio_samples.fetch_add(samples.len(), Ordering::Relaxed);
    }
}

impl Platform for NullPlatform {
    fn create_video(
        &self,
        _format: &VideoFormat,
        _color: Option<&SourceColor>,
        _window: &WindowOptions,
    ) -> Result<Box<dyn VideoOutput>, OutputError> {
        Ok(Box::new(NullVideo(self.clone())))
    }

    fn create_audio(&self, _format: &AudioFormat) -> Result<Box<dyn AudioOutput>, OutputError> {
        Ok(Box::new(NullAudio(self.clone())))
    }
}
