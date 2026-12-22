//! Stream statistics, for the app window and the stream overlay.

use std::time::{Duration, Instant};

use miroar_protocol::control::HostStats;
use miroar_protocol::video::{BitDepth, ChromaSampling, Codec, Resolution, SourceColor, VideoFormat};
use serde::Serialize;

use crate::capture::{CaptureMode, PixelCode};
use crate::platform::StatsTexts;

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
    /// From the image shown on the host to a frame ready to decode on the client (synced clocks).
    pub network_latency_ms: Option<f64>,
    /// From a frame's first datagram to the one that completes it: its time on the wire.
    pub transfer_ms: Option<f64>,
    /// From the frame received to the frame decoded.
    pub decode_ms: Option<f64>,
    /// From the frame decoded to the frame on the client's screen.
    pub display_ms: Option<f64>,
    /// From the image shown on the host to the same image on the client's screen (synced clocks).
    pub total_latency_ms: Option<f64>,
    pub rtt_ms: Option<f64>,
    /// The host over the last second: display rate, encoding, sending.
    pub host: Option<HostStats>,
    pub audio: Option<AudioStats>,
}

impl StreamStats {
    /// The latency the user sees: up to the client's screen, else up to the frame received.
    pub fn headline_latency_ms(&self) -> Option<f64> {
        self.total_latency_ms.or(self.network_latency_ms)
    }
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
    transfer_sum: Duration,
    transfer_count: u32,
}

impl StatsWindow {
    pub fn new(now: Instant) -> Self {
        Self {
            start: now,
            frames: 0,
            bytes: 0,
            latency_sum_us: 0,
            latency_count: 0,
            transfer_sum: Duration::ZERO,
            transfer_count: 0,
        }
    }

    pub fn record_frame(&mut self, bytes: usize, latency_us: Option<i64>, transfer: Option<Duration>) {
        self.frames += 1;
        self.bytes += bytes as u64;
        if let Some(latency) = latency_us {
            self.latency_sum_us += latency;
            self.latency_count += 1;
        }
        if let Some(transfer) = transfer {
            self.transfer_sum += transfer;
            self.transfer_count += 1;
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
        let transfer = (self.transfer_count > 0)
            .then(|| self.transfer_sum.as_secs_f64() * 1000.0 / f64::from(self.transfer_count));
        let stats = StreamStats {
            fps: f64::from(self.frames) / seconds,
            bitrate_mbps: self.bytes as f64 * 8.0 / seconds / 1_000_000.0,
            network_latency_ms: latency,
            transfer_ms: transfer,
            ..StreamStats::default()
        };
        *self = Self::new(now);
        Some(stats)
    }
}

/// When the first datagram of the newest video frame arrived; older frames' stragglers are ignored.
#[derive(Debug, Default)]
pub struct TransferClock {
    first: Option<(u32, Instant)>,
}

impl TransferClock {
    pub fn datagram(&mut self, frame_index: u32, now: Instant) {
        if self.first.is_none_or(|(index, _)| frame_index > index) {
            self.first = Some((frame_index, now));
        }
    }

    /// The frame's transfer, if its first datagram was seen.
    pub fn completed(&self, frame_index: u32, now: Instant) -> Option<Duration> {
        let (index, first) = self.first?;
        (index == frame_index).then(|| now.duration_since(first))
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

/// One line of the statistics panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatsRow {
    pub label: String,
    pub value: String,
    /// Something went wrong: shown in orange.
    pub is_warning: bool,
}

/// A step of the stream, in the detailed panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatsSection {
    pub title: String,
    pub rows: Vec<StatsRow>,
}

/// The statistics panel over the stream, in the user's language.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StatsPanel {
    /// The latency of the last second, with its unit; empty before the first one.
    pub latency: String,
    pub format: String,
    pub detailed_format: String,
    pub rows: Vec<StatsRow>,
    /// From host to client: where the rate drops from one step to the next, that step is stuck.
    pub sections: Vec<StatsSection>,
}

/// What the stream is: a host's format and its display's color, or a capture box's mode.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum StreamFormat {
    Host { format: VideoFormat, color: Option<SourceColor>, hdr_peak_nits: u16 },
    Capture { mode: CaptureMode, pixels: PixelCode },
}

pub fn stats_panel(stats: &StreamStats, stream: &StreamFormat, texts: &StatsTexts) -> StatsPanel {
    let number = |value: f64, digits: usize| decimal(value, digits, texts);
    let fps = |value: f64| format!("{value:.0} {}", texts.fps);
    let ms = |value: f64| format!("{} ms", number(value, 1));
    let count = |label: &str, value: u64| row(label, value.to_string(), value > 0);

    let mut frames = fps(stats.presented_fps.unwrap_or(stats.fps));
    if let Some(hz) = stats.display_hz {
        frames = format!("{frames} · {hz} Hz");
    }
    let is_capture = matches!(stream, StreamFormat::Capture { .. });
    let bitrate = format!("{:.0} Mbit/s", stats.bitrate_mbps);
    let mut rows = vec![row(&texts.frames, frames, false)];
    if !is_capture {
        rows.push(row(&texts.bitrate, bitrate.clone(), false));
    }
    rows.push(count(&texts.losses, stats.frames_lost));
    if let Some(audio) = &stats.audio {
        rows.push(row(&texts.sound, format!("{:.0} ms", audio.buffer_ms), audio.glitches() > 0));
    }

    let mut sections = Vec::new();
    if let Some(host) = &stats.host {
        let mut rows = Vec::new();
        if let Some(screen) = host.screen_fps {
            rows.push(row(&texts.screen, fps(f64::from(screen)), false));
        }
        rows.push(row(&texts.encoded, fps(f64::from(host.encoded_fps)), false));
        let encoding = format!(
            "{} · {} {}",
            ms(milliseconds(host.encode_us)),
            texts.max,
            number(milliseconds(host.encode_us_max), 1)
        );
        rows.push(row(&texts.encoding, encoding, false));
        rows.push(row(&texts.sending, ms(milliseconds(host.send_us)), false));
        if let (Some(average), Some(max)) = (host.qp_average, host.qp_max) {
            rows.push(row("QP", format!("{average} · {} {max}", texts.max), false));
        }
        if !host.has_gpu_priority {
            rows.push(row(&texts.gpu, texts.gpu_normal.clone(), true));
        }
        sections.push(StatsSection { title: texts.host.clone(), rows });
    }

    let mut link = if is_capture { Vec::new() } else { vec![row(&texts.bitrate, bitrate, false)] };
    if let Some(latency) = stats.network_latency_ms {
        link.push(row(&texts.latency, ms(latency), false));
    }
    if let Some(transfer) = stats.transfer_ms {
        link.push(row(&texts.transfer, ms(transfer), false));
    }
    if let Some(rtt) = stats.rtt_ms {
        link.push(row(&texts.round_trip, ms(rtt), false));
    }
    link.push(count(&texts.losses, stats.frames_lost));
    if !is_capture {
        link.push(row(&texts.repaired, stats.frames_recovered.to_string(), false));
    }
    let link_title = if is_capture { &texts.capture } else { &texts.link };
    sections.push(StatsSection { title: link_title.clone(), rows: link });

    let mut client = vec![row(&texts.received, fps(stats.fps), false)];
    if let Some(decoded) = stats.decoded_fps {
        client.push(row(&texts.decoded, fps(decoded), false));
    }
    if let Some(presented) = stats.presented_fps {
        client.push(row(&texts.shown, fps(presented), false));
    }
    if let Some(hz) = stats.display_hz {
        client.push(row(&texts.screen, format!("{hz} Hz"), false));
    }
    if let Some(decode) = stats.decode_ms {
        client.push(row(&texts.decoding, ms(decode), false));
    }
    if let Some(display) = stats.display_ms {
        client.push(row(&texts.displaying, ms(display), false));
    }
    sections.push(StatsSection { title: texts.client.clone(), rows: client });

    if let Some(audio) = &stats.audio {
        sections.push(StatsSection { title: texts.sound.clone(), rows: audio_rows(audio, texts) });
    }

    StatsPanel {
        latency: stats.headline_latency_ms().map(ms).unwrap_or_default(),
        format: format_text(stream, false, texts),
        detailed_format: format_text(stream, true, texts),
        rows,
        sections,
    }
}

fn audio_rows(audio: &AudioStats, texts: &StatsTexts) -> Vec<StatsRow> {
    let mut buffer = format!("{:.0} ms", audio.buffer_ms);
    if let Some(output) = audio.output_ms {
        buffer = format!("{buffer} · +{output:.0} {}", texts.output);
    }
    let mut rows = vec![
        row(&texts.buffer, buffer, false),
        row(&texts.drift, format!("{:+.0} ppm", audio.drift_ppm), false),
        row(&texts.underruns, audio.underruns.to_string(), audio.underruns > 0),
        row(&texts.overflows, audio.overflows.to_string(), audio.overflows > 0),
        row(&texts.losses, audio.packets_lost.to_string(), audio.packets_lost > 0),
    ];
    if let (Some(arrival), Some(render)) = (audio.arrival_gap_ms, audio.render_gap_ms) {
        rows.push(row(&texts.longest_gap, format!("{arrival:.0} ms · {} {render:.0} ms", texts.render), false));
    }
    rows
}

/// The stream's format; in detail, the signal and the state of the host's display.
fn format_text(stream: &StreamFormat, is_detailed: bool, texts: &StatsTexts) -> String {
    let (format, color, hdr_peak_nits) = match stream {
        StreamFormat::Host { format, color, hdr_peak_nits } => (format, color, hdr_peak_nits),
        StreamFormat::Capture { mode, pixels } => {
            let Resolution { width, height } = mode.resolution;
            return format!("{width} × {height} · {} {} · {pixels} · SDR", mode.fps, texts.fps);
        }
    };
    let chroma = match format.chroma {
        ChromaSampling::Yuv444 => "4:4:4",
        ChromaSampling::Yuv420 => "4:2:0",
    };
    let bits = match format.bit_depth {
        BitDepth::Eight => 8,
        BitDepth::Ten => 10,
    };
    let signal = match (format.hdr, is_detailed) {
        (true, true) => "HDR10 PQ BT.2020",
        (true, false) => "HDR10",
        (false, true) => "SDR sRGB BT.709",
        (false, false) => "SDR",
    };
    let codec = match format.codec {
        Codec::Hevc => "HEVC",
    };
    let mut parts = vec![codec.to_owned(), chroma.to_owned(), format!("{bits} bits"), signal.to_owned()];
    if !format.resolution.is_native() {
        parts.push(format!("{} × {}", format.resolution.width, format.resolution.height));
    }
    if !is_detailed {
        return parts.join(" · ");
    }
    if format.hdr {
        parts.push(texts.peak.replace("{nits}", &hdr_peak_nits.to_string()));
    }
    if let Some(color) = color {
        parts.push(if color.is_hdr_display {
            let capture = if color.is_hdr_capture { "HDR" } else { "8 bits" };
            texts.host_hdr.replace("{capture}", capture).replace("{nits}", &color.sdr_white_nits.to_string())
        } else {
            texts.host_sdr.clone()
        });
    }
    parts.join(" · ")
}

fn row(label: &str, value: String, is_warning: bool) -> StatsRow {
    StatsRow { label: label.to_owned(), value, is_warning }
}

fn decimal(value: f64, digits: usize, texts: &StatsTexts) -> String {
    format!("{value:.digits$}").replace('.', &texts.decimal_separator)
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
        window.record_frame(1000, None, None);
        assert_eq!(window.take(start + Duration::from_millis(500)), None);
    }

    #[test]
    fn computes_fps_bitrate_latency_then_resets() {
        let start = Instant::now();
        let mut window = StatsWindow::new(start);
        for index in 0..165 {
            let transfer = Duration::from_micros(if index % 2 == 0 { 1000 } else { 1400 });
            window.record_frame(378_788, Some(if index % 2 == 0 { 3000 } else { 5000 }), Some(transfer));
        }
        let stats = window.take(start + Duration::from_secs(1)).unwrap();
        assert_eq!(stats.fps, 165.0);
        assert!((stats.bitrate_mbps - 500.0).abs() < 0.01, "{}", stats.bitrate_mbps);
        let latency = stats.network_latency_ms.unwrap();
        assert!((latency - 3.99).abs() < 0.01, "{latency}");
        let transfer = stats.transfer_ms.unwrap();
        assert!((transfer - 1.2).abs() < 0.01, "{transfer}");
        assert_eq!(window.take(start + Duration::from_secs(2)).unwrap().fps, 0.0);
    }

    #[test]
    fn transfer_runs_from_the_first_datagram_of_a_frame() {
        let start = Instant::now();
        let at = |micros| start + Duration::from_micros(micros);
        let mut clock = TransferClock::default();
        clock.datagram(7, at(0));
        clock.datagram(7, at(600));
        assert_eq!(clock.completed(7, at(1300)), Some(Duration::from_micros(1300)));
        clock.datagram(7, at(1400));
        clock.datagram(8, at(11_000));
        clock.datagram(7, at(11_100));
        assert_eq!(clock.completed(8, at(12_000)), Some(Duration::from_micros(1000)));
        assert_eq!(clock.completed(7, at(12_100)), None);
    }

    fn values(rows: &[StatsRow]) -> Vec<(&str, &str, bool)> {
        rows.iter().map(|row| (row.label.as_str(), row.value.as_str(), row.is_warning)).collect()
    }

    fn stream() -> StreamFormat {
        StreamFormat::Host { format: VideoFormat::default(), color: None, hdr_peak_nits: 1000 }
    }

    #[test]
    fn panel_shows_the_main_figures_then_each_step() {
        let stats = StreamStats {
            fps: 164.6,
            bitrate_mbps: 498.2,
            network_latency_ms: Some(4.25),
            transfer_ms: Some(1.37),
            rtt_ms: Some(0.42),
            frames_recovered: 3,
            ..Default::default()
        };
        let panel = stats_panel(&stats, &stream(), &StatsTexts::default());
        assert_eq!(panel.latency, "4.2 ms");
        assert_eq!(
            values(&panel.rows),
            [("Frames", "165 fps", false), ("Bitrate", "498 Mbit/s", false), ("Lost", "0", false)]
        );
        let titles: Vec<_> = panel.sections.iter().map(|section| section.title.as_str()).collect();
        assert_eq!(titles, ["Link", "Client"]);
        assert_eq!(
            values(&panel.sections[0].rows),
            [
                ("Bitrate", "498 Mbit/s", false),
                ("Received after", "4.2 ms", false),
                ("Transfer", "1.4 ms", false),
                ("Round trip", "0.4 ms", false),
                ("Lost", "0", false),
                ("Repaired", "3", false)
            ]
        );
    }

    #[test]
    fn panel_follows_the_frames_from_host_to_client() {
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
        let stats = StreamStats {
            fps: 119.6,
            decoded_fps: Some(119.6),
            presented_fps: Some(118.9),
            display_hz: Some(165),
            decode_ms: Some(2.14),
            display_ms: Some(6.38),
            total_latency_ms: Some(15.2),
            network_latency_ms: Some(6.9),
            frames_lost: 2,
            host: Some(host),
            ..Default::default()
        };
        let texts = StatsTexts { decimal_separator: ",".to_owned(), ..StatsTexts::default() };
        let panel = stats_panel(&stats, &stream(), &texts);
        assert_eq!(panel.latency, "15,2 ms", "up to the client's screen");
        assert_eq!(values(&panel.rows)[..1], [("Frames", "119 fps · 165 Hz", false)]);
        assert_eq!(values(&panel.rows)[2], ("Lost", "2", true));
        assert_eq!(
            values(&panel.sections[0].rows),
            [
                ("Display", "165 fps", false),
                ("Encoded", "120 fps", false),
                ("Encoding", "6,8 ms · max 9,1", false),
                ("Sending", "2,1 ms", false),
                ("QP", "14 · max 21", false),
                ("GPU", "normal priority", true),
            ]
        );
        assert_eq!(
            values(&panel.sections[2].rows),
            [
                ("Received", "120 fps", false),
                ("Decoded", "120 fps", false),
                ("Shown", "119 fps", false),
                ("Display", "165 Hz", false),
                ("Decoding", "2,1 ms", false),
                ("To screen", "6,4 ms", false),
            ]
        );
    }

    #[test]
    fn panel_adds_the_sound_with_its_glitches() {
        let audio = AudioStats {
            buffer_ms: 17.6,
            drift_ppm: 12.0,
            underruns: 1,
            output_ms: Some(9.2),
            arrival_gap_ms: Some(16.4),
            render_gap_ms: Some(10.7),
            ..Default::default()
        };
        let stats = StreamStats { fps: 60.0, audio: Some(audio), ..Default::default() };
        let panel = stats_panel(&stats, &stream(), &StatsTexts::default());
        assert_eq!(panel.rows.last().map(|row| (row.value.as_str(), row.is_warning)), Some(("18 ms", true)));
        let sound = panel.sections.last().unwrap();
        assert_eq!(sound.title, "Sound");
        assert_eq!(
            values(&sound.rows),
            [
                ("Buffer", "18 ms · +9 output", false),
                ("Drift", "+12 ppm", false),
                ("Dropouts", "1", true),
                ("Overflows", "0", false),
                ("Lost", "0", false),
                ("Longest wait", "16 ms · render 11 ms", false),
            ]
        );
    }

    #[test]
    fn panel_of_a_capture_box_leaves_out_the_network_and_the_decoder() {
        let mode = CaptureMode { resolution: Resolution { width: 2560, height: 1440 }, fps: 60, is_compressed: false };
        let stats = StreamStats {
            fps: 60.0,
            presented_fps: Some(60.0),
            network_latency_ms: Some(3.0),
            display_ms: Some(9.0),
            total_latency_ms: Some(12.0),
            ..Default::default()
        };
        let stream = StreamFormat::Capture { mode, pixels: PixelCode::NV12_VIDEO };
        let panel = stats_panel(&stats, &stream, &StatsTexts::default());
        assert_eq!(panel.format, "2560 × 1440 · 60 fps · 420v · SDR");
        assert_eq!(values(&panel.rows), [("Frames", "60 fps", false), ("Lost", "0", false)]);
        assert_eq!(panel.sections[0].title, "Capture box");
        assert_eq!(values(&panel.sections[0].rows), [("Received after", "3.0 ms", false), ("Lost", "0", false)]);
        assert_eq!(
            values(&panel.sections[1].rows),
            [("Received", "60 fps", false), ("Shown", "60 fps", false), ("To screen", "9.0 ms", false)]
        );
    }

    #[test]
    fn format_describes_the_signal_and_in_detail_the_host_display() {
        let color = SourceColor { is_hdr_display: true, is_hdr_capture: true, sdr_white_nits: 240 };
        let format =
            VideoFormat { hdr: true, resolution: Resolution { width: 3840, height: 1080 }, ..VideoFormat::default() };
        let hdr = StreamFormat::Host { format, color: Some(color), hdr_peak_nits: 1000 };
        let panel = stats_panel(&StreamStats::default(), &hdr, &StatsTexts::default());
        assert_eq!(panel.format, "HEVC · 4:4:4 · 10 bits · HDR10 · 3840 × 1080");
        assert_eq!(
            panel.detailed_format,
            "HEVC · 4:4:4 · 10 bits · HDR10 PQ BT.2020 · 3840 × 1080 · 1000 nits peak · host in HDR, HDR capture, SDR white 240 nits"
        );
        let sdr = stats_panel(&StreamStats::default(), &stream(), &StatsTexts::default());
        assert_eq!(sdr.latency, "");
        assert_eq!(sdr.detailed_format, "HEVC · 4:4:4 · 10 bits · SDR sRGB BT.709");
    }
}
