//! The latency of a stream step by step, in the client's logs: a lag noticed while playing can be traced
//! afterwards to the step that caused it.

use std::fmt::Write;
use std::time::{Duration, Instant};

use crate::stats::StreamStats;

const REPORT_INTERVAL: Duration = Duration::from_secs(60);
/// A host's picture that stands still says nothing about the latency.
const LEAST_FRAMES: f64 = 30.0;

/// Weighted by the frames of each second.
#[derive(Debug, Clone, Copy, Default)]
struct Average {
    sum: f64,
    weight: f64,
}

impl Average {
    fn add(&mut self, value: Option<f64>, weight: f64) {
        if let Some(value) = value {
            self.sum += value * weight;
            self.weight += weight;
        }
    }

    fn get(self) -> Option<f64> {
        (self.weight > 0.0).then_some(self.sum / self.weight)
    }
}

/// From the image shown on the host to the same image on the client's screen.
#[derive(Debug, Clone, Copy, Default)]
struct Steps {
    total_ms: Average,
    /// Capture, conversion and encoding.
    host_ms: Average,
    /// Up to the frame received, encoding included.
    received_ms: Average,
    decode_ms: Average,
    display_ms: Average,
}

impl Steps {
    fn add(&mut self, stats: &StreamStats) {
        let shown = stats.presented_fps.unwrap_or(stats.fps);
        self.total_ms.add(stats.total_latency_ms, shown);
        self.display_ms.add(stats.display_ms, shown);
        self.decode_ms.add(stats.decode_ms, stats.decoded_fps.unwrap_or(stats.fps));
        self.received_ms.add(stats.network_latency_ms, stats.fps);
        self.host_ms.add(stats.host.map(|host| f64::from(host.encode_us) / 1000.0), stats.fps);
    }

    fn text(&self) -> String {
        let host = self.host_ms.get();
        let network = self.received_ms.get().zip(host).map(|(received, host)| (received - host).max(0.0));
        format!(
            "{} (host {}, network {}, decoding {}, display {})",
            ms(self.total_ms.get()),
            ms(host),
            ms(network),
            ms(self.decode_ms.get()),
            ms(self.display_ms.get())
        )
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct Period {
    steps: Steps,
    /// The second with the highest latency.
    worst: Option<(f64, Steps)>,
    seconds: u32,
    frames: f64,
    shown: f64,
    bitrate_mbps: f64,
    host_screen_fps: Average,
    host_max_ms: f64,
    rtt_ms: Average,
    has_gpu_priority: Option<bool>,
}

impl Period {
    fn add(&mut self, stats: &StreamStats) {
        self.steps.add(stats);
        self.seconds += 1;
        self.frames += stats.fps;
        self.shown += stats.presented_fps.unwrap_or(0.0);
        self.bitrate_mbps += stats.bitrate_mbps;
        self.rtt_ms.add(stats.rtt_ms, 1.0);
        if let Some(host) = &stats.host {
            self.host_screen_fps.add(host.screen_fps.map(f64::from), 1.0);
            self.host_max_ms = self.host_max_ms.max(f64::from(host.encode_us_max) / 1000.0);
            self.has_gpu_priority = Some(host.has_gpu_priority);
        }
        if let Some(total) = stats.total_latency_ms
            && self.worst.is_none_or(|(worst, _)| total > worst)
        {
            let mut steps = Steps::default();
            steps.add(stats);
            self.worst = Some((total, steps));
        }
    }

    fn line(&self, frames_lost: u64) -> Option<String> {
        if self.frames < LEAST_FRAMES {
            return None;
        }
        let per_second = |sum: f64| sum / f64::from(self.seconds);
        let mut line = format!("Latency over {}s: {}", self.seconds, self.steps.text());
        if let Some((_, steps)) = &self.worst {
            let _ = write!(line, "; worst second {}", steps.text());
        }
        let _ = write!(line, "; slowest frame on the host {:.1} ms", self.host_max_ms);
        let screen = self.host_screen_fps.get().map_or_else(|| "unknown".to_owned(), |fps| format!("{fps:.0}"));
        let _ = write!(
            line,
            "; fps: host screen {screen}, received {:.0}, shown {:.0}; {:.0} Mbit/s, round trip {}, {frames_lost} frames lost",
            per_second(self.frames),
            per_second(self.shown),
            per_second(self.bitrate_mbps),
            ms(self.rtt_ms.get())
        );
        if self.has_gpu_priority == Some(false) {
            line.push_str(", no GPU priority on the host");
        }
        Some(line)
    }
}

fn ms(value: Option<f64>) -> String {
    value.map_or_else(|| "unknown".to_owned(), |value| format!("{value:.1} ms"))
}

/// Fed with the statistics of each second, writes a line a minute.
pub struct LatencyReport {
    started: Instant,
    period: Period,
    /// Since the stream started, now and when the period started.
    frames_lost: u64,
    frames_lost_before: u64,
}

impl LatencyReport {
    pub fn new(now: Instant) -> Self {
        Self { started: now, period: Period::default(), frames_lost: 0, frames_lost_before: 0 }
    }

    pub fn add(&mut self, now: Instant, stats: &StreamStats) {
        self.period.add(stats);
        self.frames_lost = stats.frames_lost;
        if now.duration_since(self.started) >= REPORT_INTERVAL {
            self.finish();
            self.started = now;
            self.period = Period::default();
            self.frames_lost_before = self.frames_lost;
        }
    }

    /// At the end of the stream, for what the last line left out.
    pub fn finish(&self) {
        if let Some(line) = self.period.line(self.frames_lost.saturating_sub(self.frames_lost_before)) {
            log::info!("{line}");
        }
    }
}

#[cfg(test)]
mod tests {
    use miroar_protocol::control::HostStats;

    use super::*;

    fn second(fps: f64, encode_us: u32, total_ms: f64) -> StreamStats {
        StreamStats {
            fps,
            decoded_fps: Some(fps),
            presented_fps: Some(fps),
            bitrate_mbps: 400.0,
            network_latency_ms: Some(f64::from(encode_us) / 1000.0 + 2.0),
            decode_ms: Some(1.5),
            display_ms: Some(12.0),
            total_latency_ms: Some(total_ms),
            rtt_ms: Some(0.4),
            host: Some(HostStats {
                screen_fps: Some(90),
                encode_us,
                encode_us_max: 2 * encode_us,
                has_gpu_priority: true,
                ..HostStats::default()
            }),
            ..StreamStats::default()
        }
    }

    #[test]
    fn a_line_tells_the_steps_on_average_and_of_the_worst_second() {
        let mut period = Period::default();
        period.add(&second(90.0, 6_000, 21.5));
        period.add(&second(30.0, 14_000, 29.5));
        assert_eq!(
            period.line(1).as_deref(),
            Some(concat!(
                "Latency over 2s: 23.5 ms (host 8.0 ms, network 2.0 ms, decoding 1.5 ms, display 12.0 ms)",
                "; worst second 29.5 ms (host 14.0 ms, network 2.0 ms, decoding 1.5 ms, display 12.0 ms)",
                "; slowest frame on the host 28.0 ms",
                "; fps: host screen 90, received 60, shown 60; 400 Mbit/s, round trip 0.4 ms, 1 frames lost"
            ))
        );
    }

    #[test]
    fn a_hidden_window_leaves_what_is_known() {
        let mut period = Period::default();
        period.add(&StreamStats {
            total_latency_ms: None,
            display_ms: None,
            presented_fps: Some(0.0),
            ..second(90.0, 6_000, 0.0)
        });
        let line = period.line(0).unwrap();
        assert!(
            line.starts_with(
                "Latency over 1s: unknown (host 6.0 ms, network 2.0 ms, decoding 1.5 ms, display unknown); slowest"
            ),
            "{line}"
        );
    }

    #[test]
    fn a_still_picture_writes_nothing() {
        let mut period = Period::default();
        period.add(&second(2.0, 6_000, 21.5));
        assert_eq!(period.line(0), None);
    }

    #[test]
    fn each_minute_starts_over() {
        let start = Instant::now();
        let mut report = LatencyReport::new(start);
        let stats = StreamStats { frames_lost: 3, ..second(90.0, 6_000, 21.5) };
        report.add(start + Duration::from_secs(59), &stats);
        assert_eq!((report.period.seconds, report.frames_lost_before), (1, 0));
        report.add(start + REPORT_INTERVAL, &stats);
        assert_eq!((report.period.seconds, report.frames_lost_before), (0, 3));
    }
}
