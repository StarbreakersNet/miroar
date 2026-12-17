//! Découpe du son capturé en paquets de 5 ms datés.
//!
//! Un système rend le son par blocs de taille variable (WASAPI : environ 10 ms,
//! parfois moins) ; le réseau le transporte par paquets fixes
//! ([`AudioFormat::samples_per_packet`]). Le reste d'un bloc attend le suivant,
//! et la date d'un paquet est celle de son premier échantillon.

use miroar_protocol::audio::AudioFormat;

pub struct PacketSplitter {
    pending: Vec<i16>,
    packet_len: usize,
    packet_duration_us: u64,
    sample_duration_us: f64,
    pending_start_us: u64,
}

impl PacketSplitter {
    pub fn new(format: AudioFormat) -> Self {
        let packet_len = format.samples_per_packet();
        let frames_per_packet = (packet_len / usize::from(format.channels)) as u64;
        Self {
            pending: Vec::with_capacity(packet_len),
            packet_len,
            packet_duration_us: frames_per_packet * 1_000_000 / u64::from(format.sample_rate),
            sample_duration_us: 1_000_000.0 / f64::from(format.sample_rate) / f64::from(format.channels),
            pending_start_us: 0,
        }
    }

    /// Ajoute un bloc d'échantillons entrelacés dont le premier date de `capture_time_us` ;
    /// `emit` reçoit chaque paquet complet avec sa date.
    pub fn push(
        &mut self,
        samples: impl IntoIterator<Item = i16>,
        capture_time_us: u64,
        mut emit: impl FnMut(&[i16], u64),
    ) {
        if self.pending.is_empty() {
            self.pending_start_us = capture_time_us;
        } else {
            self.pending_start_us = self.leftover_start(capture_time_us);
        }
        for sample in samples {
            self.pending.push(sample);
            if self.pending.len() == self.packet_len {
                emit(&self.pending, self.pending_start_us);
                self.pending.clear();
                self.pending_start_us += self.packet_duration_us;
            }
        }
    }

    /// Le reste en attente précède immédiatement le nouveau bloc : sa date se déduit
    /// de celle du bloc, plus fiable qu'une somme de durées qui dériverait.
    fn leftover_start(&self, block_start_us: u64) -> u64 {
        let leftover_us = (self.pending.len() as f64 * self.sample_duration_us).round() as u64;
        block_start_us.saturating_sub(leftover_us)
    }

    /// Oublie le reste en attente, après une interruption du son.
    pub fn reset(&mut self) {
        self.pending.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn split(splitter: &mut PacketSplitter, len: usize, start_us: u64) -> Vec<(usize, u64)> {
        let mut packets = Vec::new();
        splitter.push((0..len).map(|value| value as i16), start_us, |packet, time| packets.push((packet.len(), time)));
        packets
    }

    #[test]
    fn splits_a_10_ms_block_into_two_packets() {
        let mut splitter = PacketSplitter::new(AudioFormat::STEREO_48K);
        assert_eq!(split(&mut splitter, 960, 1_000), [(480, 1_000), (480, 6_000)]);
    }

    #[test]
    fn leftover_waits_and_takes_the_date_of_its_first_sample() {
        let mut splitter = PacketSplitter::new(AudioFormat::STEREO_48K);
        assert_eq!(split(&mut splitter, 720, 10_000), [(480, 10_000)]);
        // 240 échantillons attendent (2,5 ms) : le bloc suivant commence à 17 500 µs.
        assert_eq!(split(&mut splitter, 240, 17_500), [(480, 15_000)]);
    }

    #[test]
    fn keeps_samples_in_order_across_blocks() {
        let mut splitter = PacketSplitter::new(AudioFormat::STEREO_48K);
        let mut packets = Vec::new();
        splitter.push(0..300, 0, |packet, _| packets.push(packet.to_vec()));
        splitter.push(300..600, 3_125, |packet, _| packets.push(packet.to_vec()));
        assert_eq!(packets, [(0..480).collect::<Vec<i16>>()]);
    }

    #[test]
    fn reset_drops_the_leftover() {
        let mut splitter = PacketSplitter::new(AudioFormat::STEREO_48K);
        split(&mut splitter, 100, 0);
        splitter.reset();
        assert_eq!(split(&mut splitter, 480, 50_000), [(480, 50_000)]);
    }
}
