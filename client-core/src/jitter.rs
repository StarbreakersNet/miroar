//! Tampon de gigue du son : absorbe l'irrégularité des arrivées sans ajouter de latence inutile.
//!
//! La sortie audio tire des échantillons à son rythme ; le réseau en pousse
//! par paquets de 5 ms. Le tampon vise `target` échantillons : au-delà de
//! `max`, il jette les plus anciens (la latence ne dérive pas) ; vide, il rend
//! du silence.

use std::collections::VecDeque;

pub struct JitterBuffer {
    queue: VecDeque<i16>,
    target: usize,
    max: usize,
    is_filling: bool,
    pub underruns: u64,
    pub dropped: u64,
}

impl JitterBuffer {
    pub fn new(target: usize, max: usize) -> Self {
        Self { queue: VecDeque::with_capacity(max), target, max, is_filling: true, underruns: 0, dropped: 0 }
    }

    pub fn len(&self) -> usize {
        self.queue.len()
    }

    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }

    pub fn target(&self) -> usize {
        self.target
    }

    /// Relève la cible (et le plafond d'autant) si elle est sous `target` : une sortie qui
    /// tire de gros blocs tomberait à court à chaque lecture avec une cible plus petite.
    pub fn raise_target(&mut self, target: usize) {
        if target > self.target {
            self.max += target - self.target;
            self.target = target;
        }
    }

    pub fn push(&mut self, samples: &[i16]) {
        self.queue.extend(samples);
        if self.queue.len() > self.max {
            let excess = self.queue.len() - self.target;
            self.queue.drain(..excess);
            self.dropped += excess as u64;
        }
    }

    /// Remplit `out` : des échantillons s'il y en a assez, du silence sinon.
    pub fn pull(&mut self, out: &mut [i16]) {
        if self.is_filling && self.queue.len() < self.target {
            out.fill(0);
            return;
        }
        self.is_filling = false;
        let available = self.queue.len().min(out.len());
        for (slot, sample) in out.iter_mut().zip(self.queue.drain(..available)) {
            *slot = sample;
        }
        if available < out.len() {
            out[available..].fill(0);
            self.underruns += 1;
            self.is_filling = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waits_for_target_before_playing() {
        let mut buffer = JitterBuffer::new(4, 16);
        buffer.push(&[1, 2]);
        let mut out = [9; 2];
        buffer.pull(&mut out);
        assert_eq!(out, [0, 0]);
        buffer.push(&[3, 4]);
        buffer.pull(&mut out);
        assert_eq!(out, [1, 2]);
    }

    #[test]
    fn underrun_gives_silence_and_refills() {
        let mut buffer = JitterBuffer::new(2, 16);
        buffer.push(&[1, 2, 3]);
        let mut out = [9; 4];
        buffer.pull(&mut out);
        assert_eq!(out, [1, 2, 3, 0]);
        assert_eq!(buffer.underruns, 1);
        buffer.push(&[5]);
        let mut one = [9; 1];
        buffer.pull(&mut one);
        assert_eq!(one, [0]);
    }

    #[test]
    fn raised_target_keeps_the_same_headroom() {
        let mut buffer = JitterBuffer::new(4, 8);
        buffer.raise_target(10);
        buffer.raise_target(6);
        assert_eq!(buffer.target(), 10);
        buffer.push(&[1; 14]);
        assert_eq!(buffer.len(), 14);
        buffer.push(&[2]);
        assert_eq!(buffer.len(), 10);
    }

    #[test]
    fn overflow_drops_oldest_back_to_target() {
        let mut buffer = JitterBuffer::new(4, 8);
        buffer.push(&[1, 2, 3, 4, 5, 6, 7, 8, 9]);
        assert_eq!(buffer.len(), 4);
        assert_eq!(buffer.dropped, 5);
        let mut out = [0; 4];
        buffer.pull(&mut out);
        assert_eq!(out, [6, 7, 8, 9]);
    }
}
