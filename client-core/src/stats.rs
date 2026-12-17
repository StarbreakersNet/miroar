//! Statistiques du flux, pour la fenêtre de l'app et la surcouche du flux.

use std::time::{Duration, Instant};

use miroar_protocol::control::HostStats;
use miroar_protocol::video::{BitDepth, ChromaSampling, SourceColor, VideoFormat};
use serde::Serialize;

use crate::platform::{DEFAULT_HDR_PEAK_NITS, HdrRendering};

const WINDOW: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamStats {
    /// Images reçues complètes (après FEC).
    pub fps: f64,
    /// Images sorties du décodeur, puis présentées à l'écran du client.
    pub decoded_fps: Option<f64>,
    pub presented_fps: Option<f64>,
    /// Fréquence maximale de l'écran du client où s'ouvre le flux.
    pub display_hz: Option<u32>,
    pub bitrate_mbps: f64,
    /// Images perdues malgré la FEC, depuis le début du flux.
    pub frames_lost: u64,
    /// Images réparées par la FEC, depuis le début du flux.
    pub frames_recovered: u64,
    /// De la capture sur l'hôte à l'image prête à décoder sur le client (horloges recalées).
    pub network_latency_ms: Option<f64>,
    pub decode_ms: Option<f64>,
    pub rtt_ms: Option<f64>,
    /// L'hôte sur la dernière seconde : cadence de l'écran, encodage, envoi.
    pub host: Option<HostStats>,
    pub audio: Option<AudioStats>,
}

/// État du son côté client ; les compteurs courent depuis le début du flux.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioStats {
    /// Son en attente, lissé sur une seconde.
    pub buffer_ms: f64,
    pub target_ms: f64,
    /// Écart de vitesse de lecture qui compense la dérive entre les horloges de l'hôte et du client.
    pub drift_ppm: f64,
    /// Tampon vide en pleine lecture : le son a manqué.
    pub underruns: u64,
    /// Tampon trop plein : le plus ancien a été jeté.
    pub overflows: u64,
    pub packets_lost: u64,
    /// Latence de la sortie du client après le tampon : bloc de rendu, pilote et marge de sécurité.
    pub output_ms: Option<f64>,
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

fn milliseconds(us: u32) -> f64 {
    f64::from(us) / 1000.0
}

/// Lignes de la surcouche, de l'hôte au client : là où la cadence baisse d'une ligne à l'autre, l'étape coince.
pub fn overlay_text(stats: &StreamStats) -> String {
    let mut lines = Vec::new();
    if let Some(host) = &stats.host {
        let mut parts = Vec::new();
        if let Some(screen) = host.screen_fps {
            parts.push(format!("écran {screen}"));
        }
        parts.push(format!("encodé {} i/s", host.encoded_fps));
        let (average, max) = (milliseconds(host.encode_us), milliseconds(host.encode_us_max));
        parts.push(format!("encodage {average:.1} ms (max {max:.1})"));
        parts.push(format!("envoi {:.1} ms", milliseconds(host.send_us)));
        if let (Some(average), Some(max)) = (host.qp_average, host.qp_max) {
            parts.push(format!("QP {average} (max {max})"));
        }
        if !host.has_gpu_priority {
            parts.push("priorité GPU normale".to_owned());
        }
        lines.push(format!("Hôte   {}", parts.join(" · ")));
    }
    let mut client = vec![format!("reçu {:.0}", stats.fps)];
    if let Some(decoded) = stats.decoded_fps {
        client.push(format!("décodé {decoded:.0}"));
    }
    if let Some(presented) = stats.presented_fps {
        client.push(format!("affiché {presented:.0}"));
    }
    let mut client = vec![format!("{} i/s", client.join(" · "))];
    if let Some(hz) = stats.display_hz {
        client.push(format!("écran {hz} Hz"));
    }
    if let Some(decode) = stats.decode_ms {
        client.push(format!("déc. {decode:.1} ms"));
    }
    lines.push(format!("Client {}", client.join(" · ")));
    let mut network = vec![format!("{:.0} Mbit/s", stats.bitrate_mbps)];
    if let Some(latency) = stats.network_latency_ms {
        network.push(format!("{latency:.1} ms"));
    }
    network.push(format!("pertes {}", stats.frames_lost));
    if let Some(audio) = &stats.audio {
        network.push(audio_text(audio));
    }
    lines.push(format!("Lien   {}", network.join(" · ")));
    lines.join("\n")
}

fn audio_text(audio: &AudioStats) -> String {
    let output = audio.output_ms.map(|output| format!(" (+{output:.0} sortie)")).unwrap_or_default();
    format!("son {:.0} ms{output} · coupures {}", audio.buffer_ms, audio.glitches())
}

/// Dernière ligne de la surcouche : ce qui est affiché, et l'état de l'écran de l'hôte.
pub fn color_text(format: &VideoFormat, color: Option<&SourceColor>, hdr_rendering: HdrRendering) -> String {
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
    if format.hdr {
        parts.push(
            match hdr_rendering {
                HdrRendering::Native => "rendu natif",
                HdrRendering::DesktopWhite => "blanc de l'hôte",
            }
            .to_owned(),
        );
        let peak = color.map_or(0, |color| color.max_luminance_nits);
        parts.push(if peak > 0 {
            format!("crête annoncée {peak} nits")
        } else {
            format!("crête annoncée {DEFAULT_HDR_PEAK_NITS} nits (défaut)")
        });
    }
    if let Some(color) = color {
        let capture = if color.is_hdr_capture { "HDR" } else { "8 bits" };
        parts.push(if color.is_hdr_display {
            format!("hôte en HDR, capture {capture}, blanc SDR {} nits", color.sdr_white_nits)
        } else {
            "hôte en SDR".to_owned()
        });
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
    fn overlay_follows_the_frames_from_pc_to_mac() {
        let stats =
            StreamStats { fps: 164.6, bitrate_mbps: 498.2, network_latency_ms: Some(4.25), ..Default::default() };
        assert_eq!(overlay_text(&stats), "Client reçu 165 i/s\nLien   498 Mbit/s · 4.2 ms · pertes 0");
        let host = HostStats {
            screen_fps: Some(165),
            encoded_fps: 120,
            encode_us: 6800,
            encode_us_max: 9140,
            send_us: 2100,
            qp_average: Some(14),
            qp_max: Some(21),
            has_gpu_priority: false,
        };
        let full = StreamStats {
            fps: 119.6,
            decoded_fps: Some(119.6),
            presented_fps: Some(118.9),
            display_hz: Some(165),
            decode_ms: Some(2.14),
            host: Some(host),
            ..stats
        };
        assert_eq!(
            overlay_text(&full),
            "Hôte   écran 165 · encodé 120 i/s · encodage 6.8 ms (max 9.1) · envoi 2.1 ms · QP 14 (max 21) · priorité GPU normale\n\
             Client reçu 120 · décodé 120 · affiché 119 i/s · écran 165 Hz · déc. 2.1 ms\n\
             Lien   498 Mbit/s · 4.2 ms · pertes 0"
        );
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
            color_text(&hdr, Some(&color), HdrRendering::Native),
            "HDR10 PQ BT.2020 4:4:4 10 bits · rendu natif · crête annoncée 1000 nits · hôte en HDR, capture HDR, blanc SDR 240 nits"
        );
        assert_eq!(
            color_text(&VideoFormat::default(), None, HdrRendering::DesktopWhite),
            "SDR sRGB BT.709 4:4:4 10 bits"
        );
    }

    #[test]
    fn overlay_shows_audio_buffer_and_glitches() {
        let audio = AudioStats { buffer_ms: 25.4, underruns: 1, packets_lost: 2, ..Default::default() };
        let stats = StreamStats { fps: 60.0, audio: Some(audio), ..Default::default() };
        assert_eq!(overlay_text(&stats), "Client reçu 60 i/s\nLien   0 Mbit/s · pertes 0 · son 25 ms · coupures 3");
    }

    #[test]
    fn overlay_adds_the_mac_output_latency_when_known() {
        let audio = AudioStats { buffer_ms: 17.6, output_ms: Some(9.2), ..Default::default() };
        assert_eq!(audio_text(&audio), "son 18 ms (+9 sortie) · coupures 0");
    }
}
