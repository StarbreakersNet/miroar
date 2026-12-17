//! Mire de test : des « images » et un son synthétiques, au rythme demandé, sans écran ni encodeur.
//!
//! Le contenu n'est pas du HEVC : il sert à éprouver le réseau, la FEC, le
//! chiffrement et l'appairage (tests de bout en bout, essai sans carte NVIDIA).
//! Chaque image porte son numéro au début, pour vérifier l'ordre à l'arrivée.

use std::thread;
use std::time::{Duration, Instant};

use miroar_protocol::audio::AudioFormat;
use miroar_protocol::now_us;
use miroar_protocol::video::VideoFormat;

use crate::media::{AudioStream, EncodedFrame, MediaBackend, MediaError, VideoStream};

/// Images clés toutes les `KEYFRAME_INTERVAL` images, comme un encodeur réel le ferait sans demande.
const KEYFRAME_INTERVAL: u64 = 600;

pub struct TestPatternBackend {
    /// Taille d'une image ordinaire ; une image clé est quatre fois plus grosse.
    pub frame_len: usize,
}

impl Default for TestPatternBackend {
    fn default() -> Self {
        Self { frame_len: 40_000 }
    }
}

impl MediaBackend for TestPatternBackend {
    fn open_video(&self, requested: &VideoFormat) -> Result<Box<dyn VideoStream>, MediaError> {
        Ok(Box::new(TestPatternVideo {
            format: *requested,
            frame_len: self.frame_len,
            next_due: Instant::now(),
            index: 0,
            buffer: Vec::new(),
        }))
    }

    fn open_audio(&self) -> Result<Box<dyn AudioStream>, MediaError> {
        Ok(Box::new(TestPatternAudio { next_due: Instant::now(), phase: 0.0 }))
    }
}

struct TestPatternVideo {
    format: VideoFormat,
    frame_len: usize,
    next_due: Instant,
    index: u64,
    buffer: Vec<u8>,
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

    fn next_frame(&mut self, timeout: Duration, force_keyframe: bool) -> Result<Option<EncodedFrame<'_>>, MediaError> {
        let wait = self.next_due.saturating_duration_since(Instant::now());
        if wait > timeout {
            thread::sleep(timeout);
            return Ok(None);
        }
        thread::sleep(wait);
        self.next_due = self.next_due.max(Instant::now() - self.interval()) + self.interval();
        let is_keyframe = force_keyframe || self.index.is_multiple_of(KEYFRAME_INTERVAL);
        self.fill(is_keyframe);
        self.index += 1;
        Ok(Some(EncodedFrame { data: &self.buffer, is_keyframe, capture_time_us: now_us(), qp: None }))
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
        let backend = TestPatternBackend { frame_len: 100 };
        let format = VideoFormat { fps: 1000, ..VideoFormat::default() };
        let mut video = backend.open_video(&format).unwrap();
        let first = video.next_frame(Duration::from_millis(50), false).unwrap().unwrap();
        assert!(first.is_keyframe);
        assert_eq!(first.data.len(), 400);
        let second = video.next_frame(Duration::from_millis(50), false).unwrap().unwrap();
        assert_eq!(&second.data[..8], &1u64.to_be_bytes());
        assert_eq!(second.data.len(), 100);
        assert!(video.next_frame(Duration::from_millis(50), true).unwrap().unwrap().is_keyframe);
    }

    #[test]
    fn audio_packets_are_5_ms() {
        let mut audio = TestPatternBackend::default().open_audio().unwrap();
        let mut samples = Vec::new();
        assert!(audio.next_packet(&mut samples, Duration::from_millis(50)).unwrap().is_some());
        assert_eq!(samples.len(), 480);
    }
}
