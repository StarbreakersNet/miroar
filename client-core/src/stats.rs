//! Statistiques du flux, pour la fenêtre de l'app et la surcouche du flux.

use std::time::{Duration, Instant};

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
    parts.push(format!("pertes {}", stats.frames_lost));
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
    }
}
