//! `miroar-server --check` : essaie la capture, l'encodeur et le son sans client, pour
//! diagnostiquer un hôte sans outils de développement.

use std::fmt;
use std::time::{Duration, Instant};

use miroar_protocol::video::{SourceColor, VideoFormat};

use crate::media::{MediaBackend, MediaError};

const FRAMES: u32 = 120;
const KEYFRAME_EVERY: u32 = 30;
const FRAME_TIMEOUT: Duration = Duration::from_millis(100);
const AUDIO_PACKETS: u32 = 200;

#[derive(Debug, Clone, PartialEq)]
pub struct VideoReport {
    pub format: VideoFormat,
    pub frames: u32,
    pub keyframes: u32,
    pub average_bytes: usize,
    pub is_annex_b: bool,
    pub elapsed: Duration,
    pub average_qp: Option<u32>,
    pub color: Option<SourceColor>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AudioReport {
    pub packets: u32,
    pub samples: usize,
}

pub fn check_video(backend: &dyn MediaBackend, requested: &VideoFormat) -> Result<VideoReport, MediaError> {
    let mut video = backend.open_video(requested)?;
    let format = video.format();
    let started = Instant::now();
    let (mut frames, mut keyframes, mut total_bytes, mut is_annex_b) = (0, 0, 0, true);
    let (mut qp_sum, mut qp_frames) = (0, 0);
    for index in 0..FRAMES {
        if let Some(frame) = video.next_frame(FRAME_TIMEOUT, index % KEYFRAME_EVERY == 0)? {
            frames += 1;
            total_bytes += frame.data.len();
            keyframes += u32::from(frame.is_keyframe);
            is_annex_b &= frame.data.starts_with(&[0, 0, 0, 1]) || frame.data.starts_with(&[0, 0, 1]);
            if let Some(qp) = frame.qp {
                qp_sum += qp;
                qp_frames += 1;
            }
        }
    }
    let average_bytes = if frames == 0 { 0 } else { total_bytes / frames as usize };
    Ok(VideoReport {
        format,
        frames,
        keyframes,
        average_bytes,
        is_annex_b,
        elapsed: started.elapsed(),
        average_qp: (qp_frames > 0).then(|| qp_sum / qp_frames),
        color: video.source_color(),
    })
}

pub fn check_audio(backend: &dyn MediaBackend) -> Result<AudioReport, MediaError> {
    let mut audio = backend.open_audio()?;
    let (mut packets, mut samples, mut buffer) = (0, 0, Vec::new());
    for _ in 0..AUDIO_PACKETS {
        if audio.next_packet(&mut buffer, FRAME_TIMEOUT)?.is_some() {
            packets += 1;
            samples += buffer.len();
        }
    }
    Ok(AudioReport { packets, samples })
}

impl fmt::Display for VideoReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let format = &self.format;
        let fps = f64::from(self.frames) / self.elapsed.as_secs_f64().max(f64::EPSILON);
        write!(
            f,
            "{} x {} à {} i/s, {:?} {:?}, HDR {} : {} images en {:.1} s ({fps:.0} i/s), {} images clés, {} Ko par image en moyenne, Annex B {}",
            format.resolution.width,
            format.resolution.height,
            format.fps,
            format.chroma,
            format.bit_depth,
            if format.hdr { "oui" } else { "non" },
            self.frames,
            self.elapsed.as_secs_f64(),
            self.keyframes,
            self.average_bytes / 1000,
            if self.is_annex_b { "oui" } else { "non" },
        )?;
        if let Some(qp) = self.average_qp {
            write!(f, ", QP moyen {qp}")?;
        }
        if let Some(color) = &self.color {
            write!(
                f,
                " ; écran {}, capture {}, blanc SDR {} nits, crête {} nits",
                if color.is_hdr_display { "en HDR" } else { "en SDR" },
                if color.is_hdr_capture { "HDR (FP16)" } else { "8 bits" },
                color.sdr_white_nits,
                color.max_luminance_nits,
            )?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_pattern::TestPatternBackend;

    #[test]
    fn reports_the_test_pattern() {
        let backend = TestPatternBackend::default();
        let report = check_video(&backend, &VideoFormat::default()).unwrap();
        assert_eq!(report.frames, FRAMES);
        assert!(report.keyframes >= FRAMES / KEYFRAME_EVERY);
        assert!(report.average_bytes > 0);
        let audio = check_audio(&backend).unwrap();
        assert_eq!(audio.packets, AUDIO_PACKETS);
        assert_eq!(audio.samples, AUDIO_PACKETS as usize * 480);
    }
}
