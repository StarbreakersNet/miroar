//! Test pattern: synthetic "frames" and audio, at the requested rate, without a display or encoder.
//!
//! The content is not HEVC: it exercises the network, FEC,
//! encryption and pairing (end-to-end tests, trying without an NVIDIA GPU).
//! Each frame carries its number at the start, to check the order on arrival.

use std::thread;
use std::time::{Duration, Instant};

use miroar_protocol::audio::AudioFormat;
use miroar_protocol::desktop_tuning::DesktopTuning;
use miroar_protocol::layout::{Area, HostWindow, Layout};
use miroar_protocol::now_us;
use miroar_protocol::video::{EncoderInfo, EncoderKind, HostDisplay, Resolution, VideoFormat};

use crate::media::{AudioStream, EncodedFrame, MediaBackend, MediaError, VideoStream};
use crate::recovery::Recovery;
use crate::side_bars::{BANDS, ScanPace, SideScan};

/// Keyframes every `KEYFRAME_INTERVAL` frames, as a real encoder would do unprompted.
const KEYFRAME_INTERVAL: u64 = 600;

pub struct TestPatternBackend {
    /// Size of an ordinary frame; a keyframe is four times larger.
    pub frame_len: usize,
    /// Width of the black bars the picture pretends to have on each side.
    pub side_bars: u32,
}

/// The window the picture pretends to have.
pub const WINDOW: HostWindow = HostWindow { area: Area { x: 100, y: 50, width: 1000, height: 600 }, radius: 8 };

impl Default for TestPatternBackend {
    fn default() -> Self {
        Self { frame_len: 40_000, side_bars: 0 }
    }
}

const DISPLAY_ID: &str = "test-pattern";
const DISPLAY_RESOLUTION: Resolution = Resolution::DUAL_FHD;

impl MediaBackend for TestPatternBackend {
    fn displays(&self) -> Vec<HostDisplay> {
        vec![HostDisplay {
            id: DISPLAY_ID.to_owned(),
            name: String::new(),
            resolution: DISPLAY_RESOLUTION,
            refresh_hz: None,
            is_primary: true,
            is_hdr: false,
            can_stream: true,
        }]
    }

    fn open_video(&self, requested: &VideoFormat, _display: Option<&str>) -> Result<Box<dyn VideoStream>, MediaError> {
        Ok(Box::new(TestPatternVideo {
            format: VideoFormat { resolution: DISPLAY_RESOLUTION.fit_within(requested.resolution), ..*requested },
            frame_len: self.frame_len,
            side_bars: self.side_bars,
            next_due: Instant::now(),
            index: 0,
            buffer: Vec::new(),
            layout: None,
        }))
    }

    fn open_audio(&self) -> Result<Box<dyn AudioStream>, MediaError> {
        Ok(Box::new(TestPatternAudio { next_due: Instant::now(), phase: 0.0 }))
    }
}

struct TestPatternVideo {
    format: VideoFormat,
    frame_len: usize,
    side_bars: u32,
    next_due: Instant,
    index: u64,
    buffer: Vec<u8>,
    layout: Option<Layout>,
}

impl TestPatternVideo {
    fn interval(&self) -> Duration {
        Duration::from_secs(1) / u32::from(self.format.fps.max(1))
    }

    fn fill(&mut self, is_keyframe: bool) {
        let len = if is_keyframe { self.frame_len * 4 } else { self.frame_len };
        self.buffer.clear();
        self.buffer.extend_from_slice(&self.index.to_be_bytes());
        let seed = self.index as u8;
        self.buffer.extend((0..len.saturating_sub(8)).map(|offset| seed.wrapping_add(offset as u8)));
    }
}

impl VideoStream for TestPatternVideo {
    fn format(&self) -> VideoFormat {
        self.format
    }

    fn display_id(&self) -> Option<String> {
        Some(DISPLAY_ID.to_owned())
    }

    fn encoder(&self) -> Option<EncoderInfo> {
        Some(EncoderInfo { kind: EncoderKind::TestPattern, gpu: String::new() })
    }

    fn can_invalidate_frames(&self) -> bool {
        true
    }

    fn can_scan_sides(&self) -> bool {
        true
    }

    fn scan_sides(&mut self, _pace: ScanPace) -> Option<SideScan> {
        Some(SideScan { left: [self.side_bars; BANDS], right: [self.side_bars; BANDS], window: None })
    }

    fn can_hide_desktop(&self) -> bool {
        true
    }

    fn hide_desktop(&mut self, tuning: Option<DesktopTuning>) {
        self.layout = tuning.map(|tuning| {
            let window = HostWindow { radius: tuning.corner_radius, ..WINDOW };
            Layout { windows: vec![window], cursor: None }
        });
    }

    fn next_frame(&mut self, timeout: Duration, recovery: Recovery) -> Result<Option<EncodedFrame<'_>>, MediaError> {
        let wait = self.next_due.saturating_duration_since(Instant::now());
        if wait > timeout {
            thread::sleep(timeout);
            return Ok(None);
        }
        thread::sleep(wait);
        self.next_due = self.next_due.max(Instant::now() - self.interval()) + self.interval();
        let is_keyframe = recovery == Recovery::Keyframe || self.index.is_multiple_of(KEYFRAME_INTERVAL);
        let is_recovery = !is_keyframe && matches!(recovery, Recovery::Invalidate { .. });
        self.fill(is_keyframe);
        self.index += 1;
        let layout = self.layout.as_ref();
        Ok(Some(EncodedFrame {
            data: &self.buffer,
            is_keyframe,
            is_recovery,
            capture_time_us: now_us(),
            qp: None,
            layout,
        }))
    }
}

struct TestPatternAudio {
    next_due: Instant,
    phase: f32,
}

impl AudioStream for TestPatternAudio {
    fn format(&self) -> AudioFormat {
        AudioFormat::STEREO_48K
    }

    fn next_packet(&mut self, out: &mut Vec<i16>, timeout: Duration) -> Result<Option<u64>, MediaError> {
        let wait = self.next_due.saturating_duration_since(Instant::now());
        if wait > timeout {
            thread::sleep(timeout);
            return Ok(None);
        }
        thread::sleep(wait);
        self.next_due += Duration::from_millis(5);
        let format = AudioFormat::STEREO_48K;
        out.clear();
        let step = 440.0 * std::f32::consts::TAU / format.sample_rate as f32;
        for _ in 0..format.samples_per_packet() / usize::from(format.channels) {
            let sample = (self.phase.sin() * 0.1 * f32::from(i16::MAX)) as i16;
            out.extend([sample, sample]);
            self.phase = (self.phase + step) % std::f32::consts::TAU;
        }
        Ok(Some(now_us()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_carry_their_index_and_keyframes_are_bigger() {
        let backend = TestPatternBackend { frame_len: 100, ..TestPatternBackend::default() };
        let format = VideoFormat { fps: 1000, ..VideoFormat::default() };
        let mut video = backend.open_video(&format, None).unwrap();
        let wait = Duration::from_millis(50);
        let first = video.next_frame(wait, Recovery::None).unwrap().unwrap();
        assert!(first.is_keyframe);
        assert_eq!(first.data.len(), 400);
        let second = video.next_frame(wait, Recovery::None).unwrap().unwrap();
        assert_eq!(&second.data[..8], &1u64.to_be_bytes());
        assert_eq!(second.data.len(), 100);
        assert!(video.next_frame(wait, Recovery::Keyframe).unwrap().unwrap().is_keyframe);
        let recovery = video.next_frame(wait, Recovery::Invalidate { frames: 2 }).unwrap().unwrap();
        assert!(recovery.is_recovery && !recovery.is_keyframe);
    }

    #[test]
    fn audio_packets_are_5_ms() {
        let mut audio = TestPatternBackend::default().open_audio().unwrap();
        let mut samples = Vec::new();
        assert!(audio.next_packet(&mut samples, Duration::from_millis(50)).unwrap().is_some());
        assert_eq!(samples.len(), 480);
    }
}
