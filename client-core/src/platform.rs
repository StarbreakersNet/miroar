//! What a system provides to the client: showing frames, playing audio.

use std::collections::HashMap;
use std::fmt;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use miroar_protocol::audio::AudioFormat;
use miroar_protocol::crop::{Crop, CropRequest};
use miroar_protocol::desktop_tuning::DesktopTuning;
use miroar_protocol::fec::CompleteFrame;
use miroar_protocol::layout::Layout;
use miroar_protocol::video::{Resolution, SourceColor, VideoFormat};
use serde::{Deserialize, Serialize};

use crate::actions::{ActionTrigger, Point, TakeTrigger};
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

/// When the window's frames leave for the screen, outside fullscreen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PresentTiming {
    /// The system lines them up with the refreshes.
    #[default]
    Synced,
    /// As soon as they are drawn: the system still puts the window together once per refresh.
    Immediate,
    /// The same, handed over as a change of the window itself.
    WithWindow,
}

/// Peak announced to the client system for an HDR stream: the HDR10 default.
pub const DEFAULT_HDR_PEAK_NITS: u16 = 1000;
pub const HDR_PEAK_RANGE_NITS: (u16, u16) = (100, 10000);
pub const MAX_VOLUME: u8 = 100;
pub const DEFAULT_READY_PAUSE_MS: u16 = 1000;
pub const MAX_READY_PAUSE_MS: u16 = 10_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowOptions {
    pub mode: WindowMode,
    pub placement: WindowPlacement,
    pub show_stats: bool,
    /// Every statistic, by step from host to client, rather than the main ones.
    #[serde(default)]
    pub show_detailed_stats: bool,
    /// HDR peak announced to the system: up to the client display's peak, the system clips at that
    /// display's own peak; above it, it compresses highlights to fit them.
    #[serde(default = "default_hdr_peak_nits")]
    pub hdr_peak_nits: u16,
    #[serde(default)]
    pub scaling: Scaling,
    #[serde(default)]
    pub is_always_on_top: bool,
    /// Stream sound, in % of the host's.
    #[serde(default = "default_volume")]
    pub volume: u8,
    #[serde(default)]
    pub is_muted: bool,
    /// Without a title bar, the shadow and thin outline of the system's other windows.
    #[serde(default = "default_has_outline")]
    pub has_outline: bool,
    /// How long the connection progress stays on screen once all its steps are done.
    #[serde(default = "default_ready_pause_ms")]
    pub ready_pause_ms: u16,
    /// The black bars a game leaves on the left and right hide by themselves.
    #[serde(default = "default_has_auto_crop")]
    pub has_auto_crop: bool,
    /// Only the host's windows show: what is behind the stream window shows between them. No effect in
    /// fullscreen, nor with a host that does not tell where its windows are.
    #[serde(default)]
    pub hides_desktop: bool,
    #[serde(default)]
    pub desktop_tuning: DesktopTuning,
    #[serde(default)]
    pub present_timing: PresentTiming,
}

impl WindowOptions {
    pub fn can_hide_desktop(&self) -> bool {
        self.mode != WindowMode::Fullscreen
    }

    /// Nothing composes a fullscreen stream: a frame out of sync would tear there.
    pub fn present_timing(&self) -> PresentTiming {
        if self.mode == WindowMode::Fullscreen { PresentTiming::Synced } else { self.present_timing }
    }

    pub fn hdr_peak_nits(&self) -> u16 {
        self.hdr_peak_nits.clamp(HDR_PEAK_RANGE_NITS.0, HDR_PEAK_RANGE_NITS.1)
    }

    pub fn ready_pause(&self) -> Duration {
        Duration::from_millis(u64::from(self.ready_pause_ms.min(MAX_READY_PAUSE_MS)))
    }

    /// Factor applied to the samples: the volume follows the ear, which hears a sound's power.
    pub fn gain(&self) -> f32 {
        if self.is_muted { 0.0 } else { (f32::from(self.volume.min(MAX_VOLUME)) / f32::from(MAX_VOLUME)).powi(2) }
    }

    /// The choices the stream window's menu makes, taken from `menu`; the others stay.
    pub fn with_menu_choices(self, menu: &Self) -> Self {
        Self {
            mode: menu.mode,
            show_stats: menu.show_stats,
            show_detailed_stats: menu.show_detailed_stats,
            is_always_on_top: menu.is_always_on_top,
            volume: menu.volume,
            is_muted: menu.is_muted,
            has_auto_crop: menu.has_auto_crop,
            hides_desktop: menu.hides_desktop,
            present_timing: menu.present_timing,
            ..self
        }
    }
}

impl Default for WindowOptions {
    fn default() -> Self {
        Self {
            mode: WindowMode::default(),
            placement: WindowPlacement::default(),
            show_stats: false,
            show_detailed_stats: false,
            hdr_peak_nits: DEFAULT_HDR_PEAK_NITS,
            scaling: Scaling::default(),
            is_always_on_top: false,
            volume: MAX_VOLUME,
            is_muted: false,
            has_outline: true,
            ready_pause_ms: DEFAULT_READY_PAUSE_MS,
            has_auto_crop: true,
            hides_desktop: false,
            desktop_tuning: DesktopTuning::default(),
            present_timing: PresentTiming::default(),
        }
    }
}

fn default_has_auto_crop() -> bool {
    true
}

fn default_has_outline() -> bool {
    true
}

fn default_hdr_peak_nits() -> u16 {
    DEFAULT_HDR_PEAK_NITS
}

fn default_volume() -> u8 {
    MAX_VOLUME
}

fn default_ready_pause_ms() -> u16 {
    DEFAULT_READY_PAUSE_MS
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

/// When a frame reached the client, on the client clock (`now_us`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FrameTimes {
    /// When the host showed the image; `None` until the clocks are synced.
    pub host_shown_us: Option<u64>,
    /// When its last datagram arrived.
    pub received_us: u64,
}

/// What the video output did since the last reading.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct OutputCounts {
    pub decoded: u64,
    /// Average time from the frame received to the frame decoded.
    pub decode_ms: Option<f64>,
    /// Average time from the frame decoded to the frame on the client's screen.
    pub display_ms: Option<f64>,
    /// Average time from the image shown on the host to the same image on the client's screen.
    pub total_latency_ms: Option<f64>,
    /// Frames the screen showed, or handed to the system if it does not tell.
    pub presented: u64,
    /// See [`StreamStats::unevenness_ms`].
    pub unevenness_ms: Option<f64>,
    /// See [`StreamStats::is_display_uncertain`].
    pub is_display_uncertain: bool,
    /// Maximum refresh rate of the display showing the stream.
    pub display_hz: Option<u32>,
}

/// Decoding and display. Called from the receive thread, which also carries the sound: `submit`
/// returns at once, and may report a decoder failure one frame late.
pub trait VideoOutput: Send {
    /// `layout`: where the host's windows are in this frame, to hide the desktop behind them; the whole
    /// picture shows without it.
    fn submit(&mut self, frame: CompleteFrame, times: FrameTimes, layout: Option<Layout>) -> Result<(), OutputError>;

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
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoaderTexts {
    /// `{name}` stands for the host's name.
    pub title: String,
    /// Instead of `title`, once every step is done.
    #[serde(default = "default_ready_text")]
    pub ready: String,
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
    #[serde(default)]
    pub menu: MenuTexts,
    #[serde(default)]
    pub stats: StatsTexts,
}

/// The stream window's menu, shown while the pointer is near the top of the stream.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MenuTexts {
    /// Over the host's name, the only place that moves the window.
    pub move_hint: String,
    pub close: String,
    pub minimize: String,
    pub fullscreen: String,
    pub stats: String,
    pub mute: String,
    pub unmute: String,
    pub volume: String,
    pub reconnect: String,
    pub stop: String,
    pub more: String,
    pub display: String,
    pub windowed: String,
    pub borderless: String,
    pub always_on_top: String,
    pub reset_position: String,
    pub detailed_stats: String,
    pub settings: String,
    /// Title of the three choices of [`PresentTiming`].
    pub present_timing: String,
    pub present_synced: String,
    pub present_immediate: String,
    pub present_with_window: String,
    /// The bar's button that hides the picture's side bars, and shows them again.
    pub crop: String,
    pub uncrop: String,
    pub auto_crop: String,
    /// The bar's button that only leaves the host's windows, and shows its desktop again.
    pub hide_desktop: String,
    pub show_desktop: String,
    /// Instead, when the host is too old for it.
    pub hide_desktop_needs_update: String,
    /// The desktop is hidden and the host has no window to show.
    pub no_host_window: String,
    /// The bar's button that takes control of the host.
    pub take_control: String,
    /// Its tooltip, and the "…" menu's item.
    pub take_control_long: String,
    /// `{code}` stands for the command's exit code.
    pub action_failed: String,
    pub action_timed_out: String,
    pub action_not_started: String,
    /// In the order of [`Quality`](crate::stats::Quality): good, fair, poor.
    pub quality: [String; 3],
}

impl Default for MenuTexts {
    fn default() -> Self {
        Self {
            move_hint: "Drag to move the window".to_owned(),
            close: "Close (stops the stream)".to_owned(),
            minimize: "Minimize".to_owned(),
            fullscreen: "Full screen".to_owned(),
            stats: "Statistics".to_owned(),
            mute: "Mute".to_owned(),
            unmute: "Unmute".to_owned(),
            volume: "Stream volume".to_owned(),
            reconnect: "Reconnect".to_owned(),
            stop: "Stop".to_owned(),
            more: "More options".to_owned(),
            display: "Display".to_owned(),
            windowed: "Window".to_owned(),
            borderless: "Borderless".to_owned(),
            always_on_top: "Always on top".to_owned(),
            reset_position: "Reset window position".to_owned(),
            detailed_stats: "Detailed statistics".to_owned(),
            settings: "Settings…".to_owned(),
            present_timing: "Showing frames (experimental)".to_owned(),
            present_synced: "Synced with the display".to_owned(),
            present_immediate: "As early as possible".to_owned(),
            present_with_window: "As early as possible, with the window".to_owned(),
            crop: "Crop".to_owned(),
            uncrop: "Back to the whole picture".to_owned(),
            auto_crop: "Automatic crop".to_owned(),
            hide_desktop: "Hide the host's desktop".to_owned(),
            show_desktop: "Show the host's desktop".to_owned(),
            hide_desktop_needs_update: "Update the host to hide its desktop".to_owned(),
            no_host_window: "No window open on the host".to_owned(),
            take_control: "Control".to_owned(),
            take_control_long: "Take control of the host".to_owned(),
            action_failed: "The command failed (code {code})".to_owned(),
            action_timed_out: "The command did not end within 5 s".to_owned(),
            action_not_started: "The command could not start".to_owned(),
            quality: ["Excellent", "Fair", "Poor"].map(str::to_owned),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct StatsTexts {
    pub decimal_separator: String,
    pub fps: String,
    pub host: String,
    pub link: String,
    pub client: String,
    pub sound: String,
    pub frames: String,
    pub bitrate: String,
    pub latency: String,
    /// From a frame's first datagram to its last one, on the client.
    pub transfer: String,
    pub round_trip: String,
    pub losses: String,
    pub repaired: String,
    pub screen: String,
    pub encoded: String,
    pub encoding: String,
    pub sending: String,
    pub gpu: String,
    /// The host's GPU did not get the high priority Miroar asks for.
    pub gpu_normal: String,
    pub received: String,
    pub decoded: String,
    pub shown: String,
    pub decoding: String,
    /// From the frame decoded to the frame on screen.
    pub displaying: String,
    /// After a time that may not be the screen's.
    pub uncertain: String,
    /// How far the time between two frames is from what it was on the host.
    pub evenness: String,
    pub buffer: String,
    pub drift: String,
    pub underruns: String,
    pub overflows: String,
    pub longest_gap: String,
    pub max: String,
    /// Client output latency, after the sound buffer.
    pub output: String,
    pub render: String,
    /// `{nits}` stands for the HDR peak announced to the system.
    pub peak: String,
    /// `{capture}` stands for the capture's depth, `{nits}` for the host's SDR white.
    pub host_hdr: String,
    pub host_sdr: String,
    /// `{size}` stands for what the window shows of the picture.
    pub cropped: String,
}

impl Default for StatsTexts {
    fn default() -> Self {
        Self {
            decimal_separator: ".".to_owned(),
            fps: "fps".to_owned(),
            host: "Host".to_owned(),
            link: "Link".to_owned(),
            client: "Client".to_owned(),
            sound: "Sound".to_owned(),
            frames: "Frames".to_owned(),
            bitrate: "Bitrate".to_owned(),
            latency: "Received after".to_owned(),
            transfer: "Transfer".to_owned(),
            round_trip: "Round trip".to_owned(),
            losses: "Lost".to_owned(),
            repaired: "Repaired".to_owned(),
            screen: "Display".to_owned(),
            encoded: "Encoded".to_owned(),
            encoding: "Encoding".to_owned(),
            sending: "Sending".to_owned(),
            gpu: "GPU".to_owned(),
            gpu_normal: "normal priority".to_owned(),
            received: "Received".to_owned(),
            decoded: "Decoded".to_owned(),
            shown: "Shown".to_owned(),
            decoding: "Decoding".to_owned(),
            displaying: "To screen".to_owned(),
            uncertain: "uncertain".to_owned(),
            evenness: "Evenness".to_owned(),
            buffer: "Buffer".to_owned(),
            drift: "Drift".to_owned(),
            underruns: "Dropouts".to_owned(),
            overflows: "Overflows".to_owned(),
            longest_gap: "Longest wait".to_owned(),
            max: "max".to_owned(),
            output: "output".to_owned(),
            render: "render".to_owned(),
            peak: "{nits} nits peak".to_owned(),
            host_hdr: "host in HDR, {capture} capture, SDR white {nits} nits".to_owned(),
            host_sdr: "host in SDR".to_owned(),
            cropped: "cropped to {size}".to_owned(),
        }
    }
}

impl Default for LoaderTexts {
    fn default() -> Self {
        Self {
            title: "Connecting to \"{name}\"".to_owned(),
            ready: default_ready_text(),
            failed: "Cannot watch \"{name}\"".to_owned(),
            steps: ["Host connection", "Pairing", "Video stream", "Audio"].map(str::to_owned),
            cancel: "Cancel".to_owned(),
            close: "Close".to_owned(),
            retry: "Try again".to_owned(),
            errors: HashMap::new(),
            menu: MenuTexts::default(),
            stats: StatsTexts::default(),
        }
    }
}

fn default_ready_text() -> String {
    "The stream is ready".to_owned()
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

/// What the stream window shows besides the stream.
#[derive(Debug, Clone)]
pub struct LoaderInfo {
    pub host_name: String,
    /// Shown under the host's name, in a corner.
    pub address: String,
    pub texts: LoaderTexts,
    /// The window offers to take control of the host, and which click does: `None` without a
    /// command for it.
    pub take_control: Option<TakeTrigger>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ViewAction {
    /// Closed it: with its button, its close button, its menu's Stop or ⌘W. Not sent when the app closes it.
    Closed,
    /// Asked to connect again after a failure.
    Retry,
    /// Asked from the menu to connect again while the stream plays.
    Reconnect,
    /// Changed a choice of the menu (mode, statistics, volume…), to keep for the next streams.
    Changed(WindowOptions),
    /// Asked for the app's settings: the stream goes on.
    OpenSettings,
    /// Asked to take control of the host; `point`: where the picture was clicked.
    TakeControl { trigger: ActionTrigger, point: Option<Point> },
    /// Chose in the menu what to hide of the picture, for [`Session::set_crop`](crate::session::Session::set_crop).
    Crop(CropRequest),
    /// The host's desktop is to be hidden or not, for [`Session::hide_desktop`](crate::session::Session::hide_desktop).
    HideDesktop(bool),
}

#[derive(Debug, Clone, PartialEq)]
pub struct ScreenPoint {
    /// From 0 to 1, from the display's top left corner.
    pub at: Point,
    /// The display, as the system numbers it: on macOS, its `CGDirectDisplayID`.
    pub display: String,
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

    /// The app's language changed, or its texts arrived after the window opened. A failure already shown
    /// keeps its own.
    fn show_texts(&self, _texts: &LoaderTexts) {}

    /// A short message over the stream, which goes away by itself.
    fn show_notice(&self, _text: &str) {}

    /// Hides the sides of the picture, or shows them again: the window follows.
    fn show_crop(&self, _crop: Crop) {}

    /// Whether the host tells where its windows are, once the stream has started: the window only offers to
    /// hide the desktop then, and may ask for it at once.
    fn allow_hiding_desktop(&self, _is_allowed: bool) {}

    /// Where a point of the host's picture is on this client's displays; `None` when it is not
    /// visible: no stream yet, window hidden, picture cut there by its scaling. A point of a hidden side
    /// bar is brought back to the nearest edge. Never on the main thread, which answers.
    fn screen_point(&self, _point: Point) -> Option<ScreenPoint> {
        None
    }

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
    pub last_layout: Arc<Mutex<Option<Layout>>>,
}

struct NullVideo(NullPlatform);

impl VideoOutput for NullVideo {
    fn submit(&mut self, frame: CompleteFrame, _times: FrameTimes, layout: Option<Layout>) -> Result<(), OutputError> {
        *self.0.last_layout.lock().unwrap_or_else(|e| e.into_inner()) = layout;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gain_follows_the_volume_squared_and_is_silent_when_muted() {
        let half = WindowOptions { volume: 50, ..WindowOptions::default() };
        assert!((half.gain() - 0.25).abs() < f32::EPSILON);
        assert!((WindowOptions::default().gain() - 1.0).abs() < f32::EPSILON);
        assert_eq!(WindowOptions { is_muted: true, ..WindowOptions::default() }.gain(), 0.0);
        assert!((WindowOptions { volume: 250, ..WindowOptions::default() }.gain() - 1.0).abs() < f32::EPSILON);
    }

    #[test]
    fn the_pause_once_ready_is_the_chosen_time_within_bounds() {
        assert_eq!(WindowOptions::default().ready_pause(), Duration::from_secs(1));
        assert_eq!(WindowOptions { ready_pause_ms: 0, ..WindowOptions::default() }.ready_pause(), Duration::ZERO);
        let long = WindowOptions { ready_pause_ms: 60_000, ..WindowOptions::default() };
        assert_eq!(long.ready_pause(), Duration::from_secs(10));
        let older: WindowOptions =
            serde_json::from_str(r#"{"mode":"windowed","placement":"center","showStats":false,"minLoaderMs":2500}"#)
                .expect("settings saved before the option");
        assert_eq!(older.ready_pause_ms, DEFAULT_READY_PAUSE_MS);
        assert!(older.has_auto_crop && !older.hides_desktop);
        assert_eq!(older.desktop_tuning, DesktopTuning::default());
        assert_eq!(older.present_timing, PresentTiming::Synced);
    }

    #[test]
    fn menu_choices_replace_only_what_the_menu_shows() {
        let saved = WindowOptions { scaling: Scaling::Fit, hdr_peak_nits: 600, ..WindowOptions::default() };
        let menu = WindowOptions {
            mode: WindowMode::Fullscreen,
            show_stats: true,
            show_detailed_stats: true,
            is_always_on_top: true,
            volume: 30,
            is_muted: true,
            has_auto_crop: false,
            hides_desktop: true,
            present_timing: PresentTiming::Immediate,
            scaling: Scaling::Native,
            ..WindowOptions::default()
        };
        let kept = saved.with_menu_choices(&menu);
        assert_eq!((kept.mode, kept.show_stats, kept.is_always_on_top), (WindowMode::Fullscreen, true, true));
        assert!(kept.show_detailed_stats && !kept.has_auto_crop && kept.hides_desktop);
        assert_eq!((kept.volume, kept.is_muted), (30, true));
        assert_eq!((kept.present_timing, kept.present_timing()), (PresentTiming::Immediate, PresentTiming::Synced));
        assert_eq!((kept.scaling, kept.hdr_peak_nits), (Scaling::Fit, 600));
    }

    #[test]
    fn texts_without_a_menu_keep_the_english_one() {
        let texts: LoaderTexts = serde_json::from_str(
            r#"{"title":"t","failed":"f","steps":["a","b","c","d"],"cancel":"c","close":"x","retry":"r"}"#,
        )
        .expect("valid texts");
        assert_eq!(texts.menu, MenuTexts::default());
        assert_eq!(texts.stats, StatsTexts::default());
    }
}
