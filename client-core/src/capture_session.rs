//! Watching a capture box: once the system's [`StreamView`] shows it, this session waits for its
//! first picture, reports its statistics every second as a host's stream does, and ends when the
//! box or the stream window goes away.

use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::capture::CaptureMode;
use crate::platform::{OutputCounts, OutputError, StreamView};
use crate::session::{EndReason, EventHandler, SessionEvent};
use crate::stats::{AudioStats, StreamStats};

/// Boxes take one to three seconds to lock onto a signal.
const FIRST_FRAME_WAIT: Duration = Duration::from_secs(8);
const POLL: Duration = Duration::from_millis(50);
const STATS_INTERVAL: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaptureRequest {
    /// [`CaptureDevice::id`](crate::capture::CaptureDevice) of a box plugged in now.
    pub device: String,
    pub mode: CaptureMode,
    pub audio: bool,
}

/// What became of the box's sound.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum CaptureSound {
    Playing,
    /// Turned off in the settings.
    Off,
    /// The user refused access to the microphone, which the system asks for any sound input.
    Denied,
    /// No sound input of the client belongs to this box.
    Missing,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CaptureError {
    /// This system cannot read capture boxes yet.
    Unsupported,
    /// The box is not plugged in.
    Missing,
    /// The user refused access to the camera, which the system asks for any video device.
    Denied,
    /// The box is there but sends no picture: nothing plugged into it, or a protected signal.
    NoPicture,
    /// The user closed the stream window meanwhile.
    Cancelled,
    /// The system refused to open the box, for example because another app holds it.
    Refused(String),
    Output(OutputError),
}

impl CaptureError {
    /// Stable code for the UI, which translates it.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Unsupported => "boxUnsupported",
            Self::Missing => "boxMissing",
            Self::Denied => "boxDenied",
            Self::NoPicture => "boxNoPicture",
            Self::Cancelled => "cancelled",
            Self::Refused(_) => "boxRefused",
            Self::Output(_) => "output",
        }
    }
}

impl fmt::Display for CaptureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported => write!(f, "capture boxes are not supported on this system"),
            Self::Missing => write!(f, "the capture box is not plugged in"),
            Self::Denied => write!(f, "access to the camera is refused"),
            Self::NoPicture => write!(f, "the capture box sends no picture"),
            Self::Cancelled => write!(f, "cancelled"),
            Self::Refused(detail) => write!(f, "the capture box did not open: {detail}"),
            Self::Output(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for CaptureError {}

impl From<OutputError> for CaptureError {
    fn from(error: OutputError) -> Self {
        Self::Output(error)
    }
}

/// What the box and the stream window did since the last reading.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CaptureCounts {
    pub received: u64,
    /// Average time from the picture timed by the system to the picture handed to Miroar.
    pub delivery_ms: Option<f64>,
    /// Since the start.
    pub dropped: u64,
    pub screen: OutputCounts,
    pub audio: Option<AudioStats>,
}

/// A box being shown; dropping it frees the box and closes the stream window.
pub trait CaptureOutput: Send {
    fn sound(&self) -> CaptureSound;

    fn take_counts(&mut self) -> CaptureCounts;

    fn show_stats(&mut self, stats: &StreamStats);

    /// Called often: the window leaves its progress once the picture and the sound are there.
    fn follow_progress(&mut self) {}

    /// The user closed the stream window.
    fn is_closed(&self) -> bool;

    /// The box is still plugged in and the system still reads it.
    fn is_running(&self) -> bool;
}

pub struct CaptureSession {
    is_stopped: Arc<AtomicBool>,
    follower: Option<JoinHandle<()>>,
}

impl CaptureSession {
    /// Blocks until the first picture. Events come from the session's own thread.
    pub fn start(
        request: &CaptureRequest,
        view: &dyn StreamView,
        on_event: EventHandler,
    ) -> Result<(Self, CaptureSound), CaptureError> {
        Self::start_within(request, view, on_event, FIRST_FRAME_WAIT)
    }

    fn start_within(
        request: &CaptureRequest,
        view: &dyn StreamView,
        on_event: EventHandler,
        first_frame_wait: Duration,
    ) -> Result<(Self, CaptureSound), CaptureError> {
        log::info!("Opening the capture box {:?} in {:?}", request.device, request.mode);
        let mut output = view.start_capture(request)?;
        wait_first_frame(output.as_mut(), first_frame_wait)?;
        let sound = output.sound();
        log::info!("The capture box sends its picture, sound: {sound:?}");
        let is_stopped = Arc::new(AtomicBool::new(false));
        let stopped = is_stopped.clone();
        let follower = thread::Builder::new()
            .name("miroar-capture".to_owned())
            .spawn(move || follow(output, &stopped, &on_event))
            .map_err(|error| OutputError::Failed(format!("capture thread: {error}")))?;
        Ok((Self { is_stopped, follower: Some(follower) }, sound))
    }
}

impl Drop for CaptureSession {
    fn drop(&mut self) {
        self.is_stopped.store(true, Ordering::Release);
        if let Some(follower) = self.follower.take() {
            let _ = follower.join();
        }
    }
}

fn wait_first_frame(output: &mut dyn CaptureOutput, wait: Duration) -> Result<(), CaptureError> {
    let start = Instant::now();
    loop {
        if output.is_closed() {
            return Err(CaptureError::Cancelled);
        }
        if output.take_counts().received > 0 {
            return Ok(());
        }
        if !output.is_running() {
            return Err(CaptureError::Refused("the system stopped it at once".to_owned()));
        }
        if start.elapsed() >= wait {
            return Err(CaptureError::NoPicture);
        }
        thread::sleep(POLL);
    }
}

fn follow(mut output: Box<dyn CaptureOutput>, is_stopped: &AtomicBool, on_event: &EventHandler) {
    let mut since = Instant::now();
    let end = loop {
        if is_stopped.load(Ordering::Acquire) {
            break EndReason::Stopped;
        }
        if output.is_closed() {
            break EndReason::WindowClosed;
        }
        if !output.is_running() {
            break EndReason::CaptureLost;
        }
        let elapsed = since.elapsed();
        if elapsed >= STATS_INTERVAL {
            since = Instant::now();
            let stats = stream_stats(&output.take_counts(), elapsed);
            output.show_stats(&stats);
            on_event(SessionEvent::Stats { stats: Box::new(stats) });
        }
        output.follow_progress();
        thread::sleep(POLL);
    };
    log::info!("Capture box closed: {end:?}");
    drop(output);
    on_event(SessionEvent::Ended { end });
}

fn stream_stats(counts: &CaptureCounts, elapsed: Duration) -> StreamStats {
    let per_second = |count: u64| count as f64 / elapsed.as_secs_f64();
    StreamStats {
        fps: per_second(counts.received),
        presented_fps: Some(per_second(counts.screen.presented)),
        display_hz: counts.screen.display_hz,
        frames_lost: counts.dropped,
        network_latency_ms: counts.delivery_ms,
        display_ms: counts.screen.display_ms,
        total_latency_ms: counts.screen.total_latency_ms,
        audio: counts.audio,
        ..StreamStats::default()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{self, Receiver};

    use miroar_protocol::video::{Resolution, SourceColor, VideoFormat};

    use super::*;
    use crate::platform::{ConnectStep, VideoOutput};

    /// A box whose picture, plug and window the test controls.
    #[derive(Clone, Default)]
    struct FakeBox {
        has_picture: Arc<AtomicBool>,
        is_unplugged: Arc<AtomicBool>,
        is_closed: Arc<AtomicBool>,
        is_freed: Arc<AtomicBool>,
    }

    struct FakeOutput(FakeBox);

    impl CaptureOutput for FakeOutput {
        fn sound(&self) -> CaptureSound {
            CaptureSound::Playing
        }

        fn take_counts(&mut self) -> CaptureCounts {
            CaptureCounts { received: u64::from(self.0.has_picture.load(Ordering::Acquire)), ..Default::default() }
        }

        fn show_stats(&mut self, _stats: &StreamStats) {}

        fn is_closed(&self) -> bool {
            self.0.is_closed.load(Ordering::Acquire)
        }

        fn is_running(&self) -> bool {
            !self.0.is_unplugged.load(Ordering::Acquire)
        }
    }

    impl Drop for FakeOutput {
        fn drop(&mut self) {
            self.0.is_freed.store(true, Ordering::Release);
        }
    }

    impl StreamView for FakeBox {
        fn show_step(&self, _step: ConnectStep) {}

        fn show_failure(&self, _title: &str, _detail: &str) {}

        fn start_video(
            &self,
            _format: &VideoFormat,
            _color: Option<&SourceColor>,
        ) -> Result<Box<dyn VideoOutput>, OutputError> {
            Err(OutputError::Failed("no host here".to_owned()))
        }

        fn start_capture(&self, _request: &CaptureRequest) -> Result<Box<dyn CaptureOutput>, CaptureError> {
            Ok(Box::new(FakeOutput(self.clone())))
        }

        fn is_closed(&self) -> bool {
            self.is_closed.load(Ordering::Acquire)
        }

        fn close(&self) {}
    }

    fn start(fake: &FakeBox) -> (Result<(CaptureSession, CaptureSound), CaptureError>, Receiver<SessionEvent>) {
        let mode = CaptureMode { resolution: Resolution { width: 1920, height: 1080 }, fps: 60, is_compressed: false };
        let request = CaptureRequest { device: "box".into(), mode, audio: true };
        let (events, received) = mpsc::channel();
        let on_event = Arc::new(move |event| {
            let _ = events.send(event);
        });
        (CaptureSession::start_within(&request, fake, on_event, Duration::from_millis(120)), received)
    }

    fn end_of(events: &Receiver<SessionEvent>) -> EndReason {
        loop {
            match events.recv_timeout(Duration::from_secs(5)).expect("the session ends") {
                SessionEvent::Ended { end } => return end,
                _ => continue,
            }
        }
    }

    fn with_picture() -> FakeBox {
        let fake = FakeBox::default();
        fake.has_picture.store(true, Ordering::Release);
        fake
    }

    #[test]
    fn a_box_without_a_picture_fails_and_is_freed() {
        let fake = FakeBox::default();
        assert_eq!(start(&fake).0.err(), Some(CaptureError::NoPicture));
        assert!(fake.is_freed.load(Ordering::Acquire));
    }

    #[test]
    fn closing_the_window_while_waiting_cancels() {
        let fake = FakeBox::default();
        fake.is_closed.store(true, Ordering::Release);
        assert_eq!(start(&fake).0.err(), Some(CaptureError::Cancelled));
    }

    #[test]
    fn statistics_follow_until_the_box_is_unplugged() {
        let fake = with_picture();
        let (session, events) = start(&fake);
        let (_session, sound) = session.expect("a box with a picture");
        assert_eq!(sound, CaptureSound::Playing);
        assert!(matches!(events.recv_timeout(Duration::from_secs(5)), Ok(SessionEvent::Stats { .. })));
        fake.is_unplugged.store(true, Ordering::Release);
        assert_eq!(end_of(&events), EndReason::CaptureLost);
        assert!(fake.is_freed.load(Ordering::Acquire));
    }

    #[test]
    fn stopping_and_closing_end_differently() {
        let (session, events) = start(&with_picture());
        drop(session);
        assert_eq!(end_of(&events), EndReason::Stopped);

        let fake = with_picture();
        let (_session, events) = start(&fake);
        fake.is_closed.store(true, Ordering::Release);
        assert_eq!(end_of(&events), EndReason::WindowClosed);
    }

    #[test]
    fn counts_become_figures_per_second() {
        let counts = CaptureCounts {
            received: 90,
            delivery_ms: Some(4.0),
            dropped: 2,
            screen: OutputCounts { presented: 60, total_latency_ms: Some(21.0), ..OutputCounts::default() },
            audio: None,
        };
        let stats = stream_stats(&counts, Duration::from_millis(1500));
        assert_eq!((stats.fps, stats.presented_fps, stats.frames_lost), (60.0, Some(40.0), 2));
        assert_eq!(stats.headline_latency_ms(), Some(21.0));
    }
}
