//! Offset between the server clock and the client clock, estimated from the control channel's ping/pong.
//!
//! The displayed latencies (image shown on the host → frame received, then shown, on the client) compare
//! two clocks: we keep the exchange with the shortest round trip over the last
//! seconds, whose estimate is the most precise.

/// Exchanges kept for the estimate.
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
    /// `client_sent_us` and `client_received_us`: client clock; `server_time_us`: server clock.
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

    /// Age, at `client_now_us`, of an instant on the server clock.
    pub fn age_us(&self, server_time_us: u64, client_now_us: u64) -> Option<i64> {
        let offset = self.best()?.offset_us;
        Some(client_now_us as i64 + offset - server_time_us as i64)
    }

    /// An instant on the server clock, on the client clock.
    pub fn to_client_us(&self, server_time_us: u64) -> Option<u64> {
        let offset = self.best()?.offset_us;
        u64::try_from(server_time_us as i64 - offset).ok()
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
        assert_eq!(clock.to_client_us(520_000), Some(19_900));
    }

    #[test]
    fn unknown_without_samples() {
        assert_eq!(ClockSync::default().age_us(1, 1), None);
    }
}
