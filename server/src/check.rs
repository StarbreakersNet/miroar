//! The hardware check (app button, `miroar-server --check`): tries capture, the encoder
//! and audio without a client, to diagnose a host that has no development tools.

use std::fmt;
use std::time::{Duration, Instant};

use miroar_protocol::video::{EncoderInfo, FormatLimit, SourceColor, VideoFormat};

use serde::Serialize;

use crate::media::{MediaBackend, MediaError};
use crate::recovery::Recovery;

const FRAMES: u32 = 120;
const KEYFRAME_EVERY: u32 = 30;
const FRAME_TIMEOUT: Duration = Duration::from_millis(100);
const AUDIO_PACKETS: u32 = 200;

#[derive(Debug, Clone, PartialEq)]
pub struct VideoReport {
    pub format: VideoFormat,
    pub frames: u32,
    pub keyframes: u32,
    /// Frames that answered a reference invalidation, when the encoder can.
    pub recoveries: u32,
    pub average_bytes: usize,
    pub is_annex_b: bool,
    pub elapsed: Duration,
    pub average_qp: Option<u32>,
    pub color: Option<SourceColor>,
    pub encoder: Option<EncoderInfo>,
    pub limits: Vec<FormatLimit>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AudioReport {
    pub packets: u32,
    pub samples: usize,
}

/// One line per part; the detail is technical text, in English like the logs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckReport {
    pub video: CheckOutcome,
    pub audio: CheckOutcome,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckOutcome {
    pub is_ok: bool,
    pub detail: String,
}

impl CheckOutcome {
    fn of<T: fmt::Display>(result: &Result<T, MediaError>) -> Self {
        match result {
            Ok(report) => Self { is_ok: true, detail: report.to_string() },
            Err(error) => Self { is_ok: false, detail: error.to_string() },
        }
    }
}

/// Video in HDR if Windows shows the display in HDR, then audio; logged as it goes.
pub fn run(backend: &dyn MediaBackend) -> CheckReport {
    for display in backend.displays() {
        log::info!("Display {:?}: {display:?}", display.name);
    }
    let requested = VideoFormat { hdr: true, ..VideoFormat::default() };
    log::info!("Checking video, requested format: {requested:?}");
    let result = check_video(backend, &requested);
    if let Ok(report) = &result {
        crate::control::log_limits(&report.limits);
    }
    let video = CheckOutcome::of(&result);
    if video.is_ok {
        log::info!("Video check passed: {}", video.detail);
    } else {
        log::error!("Video check failed: {}", video.detail);
    }
    let audio = CheckOutcome::of(&check_audio(backend));
    if audio.is_ok {
        log::info!("Audio check passed: {}", audio.detail);
    } else {
        log::error!("Audio check failed: {}", audio.detail);
    }
    CheckReport { video, audio }
}

pub fn check_video(backend: &dyn MediaBackend, requested: &VideoFormat) -> Result<VideoReport, MediaError> {
    let mut video = backend.open_video(requested, None)?;
    let format = video.format();
    let started = Instant::now();
    let (mut frames, mut keyframes, mut recoveries, mut total_bytes, mut is_annex_b) = (0, 0, 0, 0, true);
    let (mut qp_sum, mut qp_frames) = (0, 0);
    let can_invalidate = video.can_invalidate_frames();
    let mut since_keyframe = 0;
    for index in 0..FRAMES {
        let recovery = match index % KEYFRAME_EVERY {
            0 => Recovery::Keyframe,
            // The frame before the last one stays a valid reference.
            half if half == KEYFRAME_EVERY / 2 && can_invalidate && since_keyframe >= 2 => {
                Recovery::Invalidate { frames: 1 }
            }
            _ => Recovery::None,
        };
        if let Some(frame) = video.next_frame(FRAME_TIMEOUT, recovery)? {
            since_keyframe = if frame.is_keyframe { 1 } else { since_keyframe + 1 };
            frames += 1;
            total_bytes += frame.data.len();
            keyframes += u32::from(frame.is_keyframe);
            recoveries += u32::from(frame.is_recovery);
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
        recoveries,
        average_bytes,
        is_annex_b,
        elapsed: started.elapsed(),
        average_qp: (qp_frames > 0).then(|| qp_sum / qp_frames),
        color: video.source_color(),
        encoder: video.encoder(),
        limits: video.limits(),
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

impl fmt::Display for AudioReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} packets, {} samples", self.packets, self.samples)
    }
}

impl fmt::Display for VideoReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let format = &self.format;
        let fps = f64::from(self.frames) / self.elapsed.as_secs_f64().max(f64::EPSILON);
        write!(
            f,
            "{}x{} at {} fps, {:?} {:?}, HDR {}: {} frames in {:.1} s ({fps:.0} fps), {} keyframes, {} recovery frames, {} KB per frame on average, Annex B {}",
            format.resolution.width,
            format.resolution.height,
            format.fps,
            format.chroma,
            format.bit_depth,
            if format.hdr { "yes" } else { "no" },
            self.frames,
            self.elapsed.as_secs_f64(),
            self.keyframes,
            self.recoveries,
            self.average_bytes / 1000,
            if self.is_annex_b { "yes" } else { "no" },
        )?;
        if let Some(qp) = self.average_qp {
            write!(f, ", average QP {qp}")?;
        }
        if let Some(encoder) = &self.encoder {
            let experimental = if encoder.kind.is_experimental() { " (experimental)" } else { "" };
            write!(f, "; encoder {}{experimental} on {:?}", encoder.kind.name(), encoder.gpu)?;
        }
        if let Some(color) = &self.color {
            write!(
                f,
                "; display {}, capture {}, SDR white {} nits",
                if color.is_hdr_display { "HDR" } else { "SDR" },
                if color.is_hdr_capture { "HDR (FP16)" } else { "8-bit" },
                color.sdr_white_nits,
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
        assert_eq!(report.recoveries, FRAMES / KEYFRAME_EVERY);
        assert!(report.average_bytes > 0);
        let audio = check_audio(&backend).unwrap();
        assert_eq!(audio.packets, AUDIO_PACKETS);
        assert_eq!(audio.samples, AUDIO_PACKETS as usize * 480);
    }

    #[test]
    fn full_check_reports_each_part() {
        let report = run(&TestPatternBackend::default());
        assert!(report.video.is_ok && report.audio.is_ok);
        assert!(report.audio.detail.starts_with(&format!("{AUDIO_PACKETS} packets")));
    }
}
