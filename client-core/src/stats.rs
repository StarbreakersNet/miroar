//! Statistiques du flux, pour la fenêtre de l'app et la surcouche du flux.

use std::time::{Duration, Instant};

use miroar_protocol::video::{BitDepth, ChromaSampling, SourceColor, VideoFormat};
use serde::Serialize;

const WINDOW: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamStats {
    pub fps: f64,
    pub bitrate_mbps: f64,
    /// Images perdues malgré la FEC, depuis le début du flux.
    pub frames_lost: u64,
    /// Images réparées par la FEC, depuis le début du flux.
    pub frames_recovered: u64,
    /// De la capture sur le PC à l'image prête à décoder sur le Mac (horloges recalées).
    pub network_latency_ms: Option<f64>,
    pub decode_ms: Option<f64>,
    pub rtt_ms: Option<f64>,
    /// QP moyen et maximal de l'encodeur du PC sur la dernière seconde : plus bas, plus fidèle.
    pub encoder_qp: Option<u16>,
    pub encoder_qp_max: Option<u16>,
    pub audio: Option<AudioStats>,
}

/// État du son côté Mac ; les compteurs courent depuis le début du flux.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioStats {
    /// Son en attente, lissé sur une seconde.
    pub buffer_ms: f64,
    pub target_ms: f64,
    /// Écart de vitesse de lecture qui compense la dérive entre les horloges du PC et du Mac.
    pub drift_ppm: f64,
    /// Tampon vide en pleine lecture : le son a manqué.
    pub underruns: u64,
    /// Tampon trop plein : le plus ancien a été jeté.
    pub overflows: u64,
    pub packets_lost: u64,
}

impl AudioStats {
    /// Coupures audibles possibles : manques, trop-pleins et paquets perdus.
    pub fn glitches(&self) -> u64 {
        self.underruns + self.overflows + self.packets_lost
    }
}

/// Images, octets et latences reçus sur une fenêtre d'une seconde.
pub struct StatsWindow {
    start: Instant,
    frames: u32,
    bytes: u64,
    latency_sum_us: i64,
    latency_count: u32,
}

impl StatsWindow {
    pub fn new(now: Instant) -> Self {
        Self { start: now, frames: 0, bytes: 0, latency_sum_us: 0, latency_count: 0 }
    }

    pub fn record_frame(&mut self, bytes: usize, latency_us: Option<i64>) {
        self.frames += 1;
        self.bytes += bytes as u64;
        if let Some(latency) = latency_us {
            self.latency_sum_us += latency;
            self.latency_count += 1;
        }
    }

    /// Rend les statistiques de la fenêtre écoulée et repart à zéro ; `None` avant une seconde.
    pub fn take(&mut self, now: Instant) -> Option<StreamStats> {
        let elapsed = now.duration_since(self.start);
        if elapsed < WINDOW {
            return None;
        }
        let seconds = elapsed.as_secs_f64();
        let latency =
            (self.latency_count > 0).then(|| self.latency_sum_us as f64 / f64::from(self.latency_count) / 1000.0);
        let stats = StreamStats {
            fps: f64::from(self.frames) / seconds,
            bitrate_mbps: self.bytes as f64 * 8.0 / seconds / 1_000_000.0,
            network_latency_ms: latency,
            ..StreamStats::default()
        };
        *self = Self::new(now);
        Some(stats)
    }
}

/// Texte court de la surcouche, en unités universelles (pas de traduction nécessaire).
pub fn overlay_text(stats: &StreamStats) -> String {
    let mut parts = vec![format!("{:.0} i/s", stats.fps), format!("{:.0} Mbit/s", stats.bitrate_mbps)];
    if let Some(latency) = stats.network_latency_ms {
        parts.push(format!("{latency:.1} ms"));
    }
    if let Some(decode) = stats.decode_ms {
        parts.push(format!("déc. {decode:.1} ms"));
    }
    if let (Some(average), Some(max)) = (stats.encoder_qp, stats.encoder_qp_max) {
        parts.push(format!("QP {average} (max {max})"));
    }
    parts.push(format!("pertes {}", stats.frames_lost));
    if let Some(audio) = &stats.audio {
        parts.push(format!("son {:.0} ms · coupures {}", audio.buffer_ms, audio.glitches()));
    }
    parts.join(" · ")
}

/// Seconde ligne de la surcouche : ce qui est affiché, et l'état de l'écran du PC.
pub fn color_text(format: &VideoFormat, color: Option<&SourceColor>) -> String {
    let chroma = match format.chroma {
        ChromaSampling::Yuv444 => "4:4:4",
        ChromaSampling::Yuv420 => "4:2:0",
    };
    let bits = match format.bit_depth {
        BitDepth::Eight => 8,
        BitDepth::Ten => 10,
    };
    let signal = if format.hdr { "HDR10 PQ BT.2020" } else { "SDR sRGB BT.709" };
    let mut parts = vec![format!("{signal} {chroma} {bits} bits")];
    if let Some(color) = color {
        let capture = if color.is_hdr_capture { "HDR" } else { "8 bits" };
        parts.push(if color.is_hdr_display {
            format!("PC en HDR, capture {capture}, blanc SDR {} nits", color.sdr_white_nits)
        } else {
            "PC en SDR".to_owned()
        });
        if color.is_hdr_display && color.max_luminance_nits > 0 {
            parts.push(format!("crête {} nits", color.max_luminance_nits));
        }
    }
    parts.join(" · ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waits_for_a_full_window() {
        let start = Instant::now();
        let mut window = StatsWindow::new(start);
        window.record_frame(1000, None);
        assert_eq!(window.take(start + Duration::from_millis(500)), None);
    }

    #[test]
    fn computes_fps_bitrate_latency_then_resets() {
        let start = Instant::now();
        let mut window = StatsWindow::new(start);
        for index in 0..165 {
            window.record_frame(378_788, Some(if index % 2 == 0 { 3000 } else { 5000 }));
        }
        let stats = window.take(start + Duration::from_secs(1)).unwrap();
        assert_eq!(stats.fps, 165.0);
        assert!((stats.bitrate_mbps - 500.0).abs() < 0.01, "{}", stats.bitrate_mbps);
        let latency = stats.network_latency_ms.unwrap();
        assert!((latency - 3.99).abs() < 0.01, "{latency}");
        assert_eq!(window.take(start + Duration::from_secs(2)).unwrap().fps, 0.0);
    }

    #[test]
    fn overlay_is_compact() {
        let stats =
            StreamStats { fps: 164.6, bitrate_mbps: 498.2, network_latency_ms: Some(4.25), ..Default::default() };
        assert_eq!(overlay_text(&stats), "165 i/s · 498 Mbit/s · 4.2 ms · pertes 0");
        let with_qp = StreamStats { encoder_qp: Some(14), encoder_qp_max: Some(21), ..stats };
        assert_eq!(overlay_text(&with_qp), "165 i/s · 498 Mbit/s · 4.2 ms · QP 14 (max 21) · pertes 0");
    }

    #[test]
    fn color_line_describes_signal_and_pc_display() {
        let color = SourceColor {
            is_hdr_display: true,
            is_hdr_capture: true,
            sdr_white_nits: 240,
            max_luminance_nits: 1000,
            max_full_frame_nits: 400,
            min_luminance_millinits: 5,
        };
        let hdr = VideoFormat { hdr: true, ..VideoFormat::default() };
        assert_eq!(
            color_text(&hdr, Some(&color)),
            "HDR10 PQ BT.2020 4:4:4 10 bits · PC en HDR, capture HDR, blanc SDR 240 nits · crête 1000 nits"
        );
        assert_eq!(color_text(&VideoFormat::default(), None), "SDR sRGB BT.709 4:4:4 10 bits");
    }

    #[test]
    fn overlay_shows_audio_buffer_and_glitches() {
        let audio = AudioStats { buffer_ms: 25.4, underruns: 1, packets_lost: 2, ..Default::default() };
        let stats = StreamStats { fps: 60.0, audio: Some(audio), ..Default::default() };
        assert_eq!(overlay_text(&stats), "60 i/s · 0 Mbit/s · pertes 0 · son 25 ms · coupures 3");
    }
}
