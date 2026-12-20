//! Stream statistics, for the app window and the stream overlay.

use std::time::{Duration, Instant};

use miroar_protocol::control::HostStats;
use miroar_protocol::video::{BitDepth, ChromaSampling, SourceColor, VideoFormat};
use serde::Serialize;

const WINDOW: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamStats {
    /// Complete frames received (after FEC).
    pub fps: f64,
    /// Frames out of the decoder, then presented on the client's display.
    pub decoded_fps: Option<f64>,
    pub presented_fps: Option<f64>,
    /// Maximum refresh rate of the client display where the stream opens.
    pub display_hz: Option<u32>,
    pub bitrate_mbps: f64,
    /// Frames lost despite FEC, since the stream started.
    pub frames_lost: u64,
    /// Frames repaired by FEC, since the stream started.
    pub frames_recovered: u64,
    /// From capture on the host to a frame ready to decode on the client (synced clocks).
    pub network_latency_ms: Option<f64>,
    pub decode_ms: Option<f64>,
    pub rtt_ms: Option<f64>,
    /// The host over the last second: display rate, encoding, sending.
    pub host: Option<HostStats>,
    pub audio: Option<AudioStats>,
}

/// Audio state on the client; counters run since the stream started.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioStats {
    /// Audio waiting, smoothed over one second.
    pub buffer_ms: f64,
    pub target_ms: f64,
    /// Read speed offset that compensates the drift between the host and client clocks.
    pub drift_ppm: f64,
    /// Buffer empty during playback: audio ran out.
    pub underruns: u64,
    /// Buffer too full: the oldest was dropped.
    pub overflows: u64,
    pub packets_lost: u64,
    /// Client output latency after the buffer: render block, driver and safety margin.
    pub output_ms: Option<f64>,
    /// Longest wait between two audio packets from the host, over the last second.
    pub arrival_gap_ms: Option<f64>,
    /// Longest wait between two pulls of the client output, over the last second.
    pub render_gap_ms: Option<f64>,
}

impl AudioStats {
    /// Possibly audible glitches: underruns, overflows and lost packets.
    pub fn glitches(&self) -> u64 {
        self.underruns + self.overflows + self.packets_lost
    }
}

/// Frames, bytes and latencies received over a one-second window.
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

    /// Returns the statistics of the elapsed window and starts over; `None` before one second.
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

/// The connection as the stream window's menu shows it, with a colored dot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quality {
    Good,
    Fair,
    Poor,
}

const FAIR_LATENCY_MS: f64 = 10.0;
const POOR_LATENCY_MS: f64 = 30.0;

impl Quality {
    /// From the latency of the last second and the frames lost during it; `None` before any latency.
    pub fn of(latency_ms: Option<f64>, new_losses: u64) -> Option<Self> {
        let latency = latency_ms?;
        let by_latency = if latency >= POOR_LATENCY_MS {
            Self::Poor
        } else if latency >= FAIR_LATENCY_MS {
            Self::Fair
        } else {
            Self::Good
        };
        Some(if new_losses > 0 { by_latency.max(Self::Fair) } else { by_latency })
    }

    pub fn index(self) -> usize {
        match self {
            Self::Good => 0,
            Self::Fair => 1,
            Self::Poor => 2,
        }
    }

    fn max(self, other: Self) -> Self {
        if self.index() >= other.index() { self } else { other }
    }
}

fn milliseconds(us: u32) -> f64 {
    f64::from(us) / 1000.0
}

/// Overlay lines, from host to client: where the rate drops from one line to the next, that step is stuck.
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
    lines.push(format!("Lien   {}", network.join(" · ")));
    if let Some(audio) = &stats.audio {
        lines.push(format!("Son    {}", audio_text(audio)));
    }
    lines.join("\n")
}

fn audio_text(audio: &AudioStats) -> String {
    let output = audio.output_ms.map(|output| format!(" (+{output:.0} sortie)")).unwrap_or_default();
    let mut parts = vec![
        format!("{:.0} ms{output}", audio.buffer_ms),
        format!("{:+.0} ppm", audio.drift_ppm),
        format!("manques {} · trop-pleins {} · pertes {}", audio.underruns, audio.overflows, audio.packets_lost),
    ];
    if let (Some(arrival), Some(render)) = (audio.arrival_gap_ms, audio.render_gap_ms) {
        parts.push(format!("écart max arrivée {arrival:.0} ms · rendu {render:.0} ms"));
    }
    parts.join(" · ")
}

/// Last overlay line: what is shown, and the state of the host's display.
pub fn color_text(format: &VideoFormat, color: Option<&SourceColor>, hdr_peak_nits: u16) -> String {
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
        parts.push(format!("crête annoncée {hdr_peak_nits} nits"));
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
    fn quality_follows_latency_and_losses() {
        assert_eq!(Quality::of(None, 0), None);
        assert_eq!(Quality::of(Some(3.0), 0), Some(Quality::Good));
        assert_eq!(Quality::of(Some(3.0), 2), Some(Quality::Fair));
        assert_eq!(Quality::of(Some(12.0), 0), Some(Quality::Fair));
        assert_eq!(Quality::of(Some(45.0), 1), Some(Quality::Poor));
    }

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
        let color = SourceColor { is_hdr_display: true, is_hdr_capture: true, sdr_white_nits: 240 };
        let hdr = VideoFormat { hdr: true, ..VideoFormat::default() };
        assert_eq!(
            color_text(&hdr, Some(&color), 1000),
            "HDR10 PQ BT.2020 4:4:4 10 bits · crête annoncée 1000 nits · hôte en HDR, capture HDR, blanc SDR 240 nits"
        );
        assert_eq!(color_text(&VideoFormat::default(), None, 1000), "SDR sRGB BT.709 4:4:4 10 bits");
    }

    #[test]
    fn overlay_shows_audio_on_its_own_line() {
        let audio =
            AudioStats { buffer_ms: 25.4, drift_ppm: -42.4, underruns: 1, packets_lost: 2, ..Default::default() };
        let stats = StreamStats { fps: 60.0, audio: Some(audio), ..Default::default() };
        assert_eq!(
            overlay_text(&stats),
            "Client reçu 60 i/s\nLien   0 Mbit/s · pertes 0\nSon    25 ms · -42 ppm · manques 1 · trop-pleins 0 · pertes 2"
        );
    }

    #[test]
    fn audio_line_adds_the_output_latency_and_the_gaps_when_known() {
        let audio = AudioStats {
            buffer_ms: 17.6,
            drift_ppm: 12.0,
            output_ms: Some(9.2),
            arrival_gap_ms: Some(16.4),
            render_gap_ms: Some(10.7),
            ..Default::default()
        };
        assert_eq!(
            audio_text(&audio),
            "18 ms (+9 sortie) · +12 ppm · manques 0 · trop-pleins 0 · pertes 0 · écart max arrivée 16 ms · rendu 11 ms"
        );
    }
}
