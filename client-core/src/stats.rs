//! Statistiques du flux, pour la surcouche d'informations.

use std::time::{Duration, Instant};

use serde::Serialize;

const WINDOW: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamStats {
    pub fps: f64,
    pub bitrate_mbps: f64,
    pub frames_lost: u64,
}

/// Images et octets reçus sur une fenêtre d'une seconde.
pub struct StatsWindow {
    start: Instant,
    frames: u32,
    bytes: u64,
}

impl StatsWindow {
    pub fn new(now: Instant) -> Self {
        Self { start: now, frames: 0, bytes: 0 }
    }

    pub fn record_frame(&mut self, bytes: usize) {
        self.frames += 1;
        self.bytes += bytes as u64;
    }

    /// Rend les statistiques et repart à zéro, une fois la fenêtre écoulée.
    pub fn take(&mut self, now: Instant, frames_lost: u64) -> Option<StreamStats> {
        let elapsed = now.duration_since(self.start);
        if elapsed < WINDOW {
            return None;
        }
        let seconds = elapsed.as_secs_f64();
        let stats = StreamStats {
            fps: f64::from(self.frames) / seconds,
            bitrate_mbps: self.bytes as f64 * 8.0 / seconds / 1_000_000.0,
            frames_lost,
        };
        *self = Self::new(now);
        Some(stats)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waits_for_a_full_window() {
        let start = Instant::now();
        let mut window = StatsWindow::new(start);
        window.record_frame(1000);
        assert_eq!(window.take(start + Duration::from_millis(500), 0), None);
    }

    #[test]
    fn computes_fps_and_bitrate_then_resets() {
        let start = Instant::now();
        let mut window = StatsWindow::new(start);
        for _ in 0..165 {
            window.record_frame(378_788);
        }
        let stats = window.take(start + Duration::from_secs(1), 2).unwrap();
        assert_eq!(stats.fps, 165.0);
        assert!((stats.bitrate_mbps - 500.0).abs() < 0.01, "{}", stats.bitrate_mbps);
        assert_eq!(stats.frames_lost, 2);
        assert_eq!(window.take(start + Duration::from_secs(2), 2).unwrap().fps, 0.0);
    }
}
