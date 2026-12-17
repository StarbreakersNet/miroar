//! Écart entre l'horloge du serveur et celle du client, estimé par les ping/pong du canal de contrôle.
//!
//! La latence affichée (capture sur l'hôte → image décodée sur le client) compare
//! deux horloges : on garde l'échange au plus court aller-retour des dernières
//! secondes, dont l'estimation est la plus précise.

/// Échanges gardés pour l'estimation.
const WINDOW: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Sample {
    rtt_us: u64,
    offset_us: i64,
}

#[derive(Debug, Default)]
pub struct ClockSync {
    samples: Vec<Sample>,
}

impl ClockSync {
    /// `client_sent_us` et `client_received_us` : horloge du client ; `server_time_us` : celle du serveur.
    pub fn record(&mut self, client_sent_us: u64, server_time_us: u64, client_received_us: u64) {
        let rtt_us = client_received_us.saturating_sub(client_sent_us);
        let midpoint = client_sent_us + rtt_us / 2;
        let offset_us = server_time_us as i64 - midpoint as i64;
        if self.samples.len() == WINDOW {
            self.samples.remove(0);
        }
        self.samples.push(Sample { rtt_us, offset_us });
    }

    fn best(&self) -> Option<Sample> {
        self.samples.iter().min_by_key(|sample| sample.rtt_us).copied()
    }

    pub fn rtt_us(&self) -> Option<u64> {
        self.best().map(|sample| sample.rtt_us)
    }

    /// Âge, au moment `client_now_us`, d'un instant de l'horloge du serveur.
    pub fn age_us(&self, server_time_us: u64, client_now_us: u64) -> Option<i64> {
        let offset = self.best()?.offset_us;
        Some(client_now_us as i64 + offset - server_time_us as i64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn estimates_offset_from_shortest_round_trip() {
        let mut clock = ClockSync::default();
        clock.record(1_000, 501_500, 2_000);
        clock.record(10_000, 510_200, 10_200);
        assert_eq!(clock.rtt_us(), Some(200));
        assert_eq!(clock.age_us(520_000, 20_500), Some(600));
    }

    #[test]
    fn unknown_without_samples() {
        assert_eq!(ClockSync::default().age_us(1, 1), None);
    }
}
