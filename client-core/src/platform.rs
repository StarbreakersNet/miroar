//! What a system provides to the client: showing frames, playing audio.

use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

use miroar_protocol::audio::AudioFormat;
use miroar_protocol::fec::CompleteFrame;
use miroar_protocol::video::{Resolution, SourceColor, VideoFormat};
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

    /// The first sound arrived, or the stream has none: the window can leave its progress for the stream.
    fn audio_started(&mut self) {}
}

pub trait AudioOutput: Send {
    /// Interleaved samples, `capture_time_us` on the server clock; `lost_packets`
    /// packets of the same length are missing right before this one.
    fn push(&mut self, samples: &[i16], capture_time_us: u64, lost_packets: u32);

    fn stats(&self) -> Option<AudioStats> {
        None
    }
}

/// Where a connection stands, shown in the stream window until the stream plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ConnectStep {
    Host,
    /// Only for a host not paired yet; shown as done otherwise.
    Pairing,
    Video,
    Audio,
}

impl ConnectStep {
    pub const ALL: [Self; 4] = [Self::Host, Self::Pairing, Self::Video, Self::Audio];
}

/// The stream window's texts until the stream plays. The front end translates them; English until it has.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoaderTexts {
    /// `{name}` stands for the host's name.
    pub title: String,
    /// `{name}` stands for the host's name.
    pub failed: String,
    /// In the order of [`ConnectStep::ALL`].
    pub steps: [String; 4],
    pub cancel: String,
    pub close: String,
    pub retry: String,
    /// By error code ([`SessionError::code`](crate::session::SessionError::code)); `{address}` stands for the host's name.
    #[serde(default)]
    pub errors: HashMap<String, String>,
}

impl Default for LoaderTexts {
    fn default() -> Self {
        Self {
            title: "Connecting to \"{name}\"".to_owned(),
            failed: "Cannot watch \"{name}\"".to_owned(),
            steps: ["Host connection", "Pairing", "Video stream", "Audio"].map(str::to_owned),
            cancel: "Cancel".to_owned(),
            close: "Close".to_owned(),
            retry: "Try again".to_owned(),
            errors: HashMap::new(),
        }
    }
}

impl LoaderTexts {
    pub fn title(&self, host_name: &str) -> String {
        self.title.replace("{name}", host_name)
    }

    /// The failure's title and its explanation: the translated one, else `fallback`.
    pub fn failure(&self, host_name: &str, code: &str, fallback: &str) -> (String, String) {
        let detail =
            self.errors.get(code).map_or_else(|| fallback.to_owned(), |text| text.replace("{address}", host_name));
        (self.failed.replace("{name}", host_name), detail)
    }
}

/// What the stream window shows until the stream plays.
#[derive(Debug, Clone)]
pub struct LoaderInfo {
    pub host_name: String,
    /// Shown under the host's name, in a corner.
    pub address: String,
    pub texts: LoaderTexts,
}

/// What the user did in the stream window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewAction {
    /// Closed it: with its button, its close button or ⌘W. Not sent when the app closes it.
    Closed,
    /// Asked to connect again after a failure.
    Retry,
}

/// Called on the main thread: hand any long work to another thread.
pub type ViewHandler = Arc<dyn Fn(ViewAction) + Send + Sync>;

/// The stream window, opened as soon as a connection starts: it shows its progress, then the stream.
/// It closes once dropped along with the video output it started.
pub trait StreamView: Send + Sync {
    fn show_step(&self, step: ConnectStep);

    /// Replaces the progress until the user closes the window or retries.
    fn show_failure(&self, title: &str, detail: &str);

    /// The progress stays over the stream until its first image and sound.
    fn start_video(
        &self,
        format: &VideoFormat,
        color: Option<&SourceColor>,
    ) -> Result<Box<dyn VideoOutput>, OutputError>;

    fn is_closed(&self) -> bool;

    fn close(&self);

    /// Whether a window is on screen: not on systems without native display yet.
    fn is_shown(&self) -> bool {
        true
    }
}

pub trait Platform: Send + Sync {
    /// `expected`: the stream's likely size, to open the window at its final size; corrected when
    /// the stream starts.
    fn open_view(
        &self,
        window: &WindowOptions,
        expected: Option<Resolution>,
        loader: LoaderInfo,
        on_action: ViewHandler,
    ) -> Result<Arc<dyn StreamView>, OutputError>;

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

impl NullPlatform {
    pub fn view(&self) -> NullView {
        NullView { platform: self.clone(), is_closed: AtomicBool::new(false) }
    }
}

/// No window: the stream is only counted.
pub struct NullView {
    platform: NullPlatform,
    is_closed: AtomicBool,
}

impl StreamView for NullView {
    fn show_step(&self, _step: ConnectStep) {}

    fn show_failure(&self, _title: &str, _detail: &str) {}

    fn start_video(
        &self,
        _format: &VideoFormat,
        _color: Option<&SourceColor>,
    ) -> Result<Box<dyn VideoOutput>, OutputError> {
        Ok(Box::new(NullVideo(self.platform.clone())))
    }

    fn is_closed(&self) -> bool {
        self.is_closed.load(Ordering::Acquire)
    }

    fn close(&self) {
        self.is_closed.store(true, Ordering::Release);
    }

    fn is_shown(&self) -> bool {
        false
    }
}

impl Platform for NullPlatform {
    fn open_view(
        &self,
        _window: &WindowOptions,
        _expected: Option<Resolution>,
        _loader: LoaderInfo,
        _on_action: ViewHandler,
    ) -> Result<Arc<dyn StreamView>, OutputError> {
        Ok(Arc::new(self.view()))
    }

    fn create_audio(&self, _format: &AudioFormat) -> Result<Box<dyn AudioOutput>, OutputError> {
        Ok(Box::new(NullAudio(self.clone())))
    }
}
