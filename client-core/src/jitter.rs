//! Tampon de gigue du son : absorbe l'irrégularité des arrivées et la dérive des horloges.
//!
//! Le réseau pousse le son au rythme de l'horloge de l'hôte, la sortie le tire au
//! rythme de celle du client : les deux ne battent jamais exactement à la même
//! fréquence (quelques dizaines de ppm d'écart). Sans correction, le tampon se
//! vide ou déborde au bout de quelques minutes. Le tampon vise donc un
//! remplissage (`target`) et lit un peu plus vite ou plus lentement (au plus
//! [`MAX_DRIFT`]) pour y revenir, par interpolation cubique.
//!
//! Une coupure franche dans une onde s'entend comme un clic : chaque rupture
//! (manque, trop-plein, paquet perdu) passe par un fondu ou un fondu enchaîné
//! de l'ordre de la milliseconde. Un manque relève la marge, jusqu'à un plafond ;
//! elle redescend d'une milliseconde par [`RELAX_SECONDS`] sans manque, pour
//! qu'un accroc passager (création du décodeur vidéo…) ne coûte pas de la
//! latence pour toute la session.

use std::collections::VecDeque;

use crate::stats::AudioStats;

/// Trames lues autour de la position : deux avant, deux après (interpolation cubique).
const CONTEXT_FRAMES: usize = 4;
/// Fondu enchaîné à une coupure : 64 trames, 1,3 ms à 48 kHz.
const SPLICE_FRAMES: usize = 64;
const FADE_SECONDS: f64 = 0.002;
/// Écart de lecture par milliseconde d'écart à la cible : 1 ms d'avance lit 100 ppm plus vite.
const DRIFT_PER_MS: f64 = 100e-6;
/// 1000 ppm : 1,7 cent de hauteur, inaudible, et dix fois la dérive d'horloges courantes.
pub const MAX_DRIFT: f64 = 1e-3;
const LEVEL_SMOOTHING_SECONDS: f64 = 1.0;
/// Un silence plus court après un manque est un retard du réseau, pas une pause du son.
const SHORT_GAP_SECONDS: f64 = 0.2;
pub const RELAX_SECONDS: f64 = 5.0;

#[derive(Debug, Clone, Copy)]
pub struct JitterConfig {
    pub sample_rate: u32,
    pub channels: usize,
    /// Marge au-dessus du bloc que la sortie tire à chaque rendu.
    pub margin_ms: u32,
    /// Plafond de la marge, relevée à chaque manque.
    pub max_margin_ms: u32,
    pub margin_step_ms: u32,
    /// Avance tolérée au-delà de la cible avant de jeter le plus ancien.
    pub headroom_ms: u32,
}

pub struct JitterBuffer {
    queue: VecDeque<i16>,
    channels: usize,
    sample_rate: f64,
    block: usize,
    margin: usize,
    min_margin: usize,
    max_margin: usize,
    stable_frames: usize,
    margin_step: usize,
    headroom: usize,
    is_filling: bool,
    has_played: bool,
    silent_frames: usize,
    position: f64,
    ratio: f64,
    level: Option<f64>,
    fade_len: usize,
    fade_in_left: usize,
    last_frame: Vec<f32>,
    underruns: u64,
    overflows: u64,
}

impl JitterBuffer {
    pub fn new(config: JitterConfig) -> Self {
        let frames = |ms: u32| (u64::from(config.sample_rate) * u64::from(ms) / 1000) as usize;
        let channels = config.channels.max(1);
        let capacity = frames(config.max_margin_ms + config.headroom_ms + 250) * channels;
        Self {
            queue: VecDeque::with_capacity(capacity),
            channels,
            sample_rate: f64::from(config.sample_rate),
            block: 0,
            margin: frames(config.margin_ms),
            min_margin: frames(config.margin_ms),
            stable_frames: 0,
            max_margin: frames(config.max_margin_ms),
            margin_step: frames(config.margin_step_ms),
            headroom: frames(config.headroom_ms),
            is_filling: true,
            has_played: false,
            silent_frames: 0,
            position: 0.0,
            ratio: 1.0,
            level: None,
            fade_len: ((f64::from(config.sample_rate) * FADE_SECONDS) as usize).max(1),
            fade_in_left: 0,
            last_frame: vec![0.0; channels],
            underruns: 0,
            overflows: 0,
        }
    }

    pub fn frames(&self) -> usize {
        self.queue.len() / self.channels
    }

    /// Cible en trames : le plus grand bloc tiré par la sortie, plus la marge.
    pub fn target(&self) -> usize {
        self.block + self.margin
    }

    fn max(&self) -> usize {
        self.target() + self.headroom
    }

    pub fn push(&mut self, samples: &[i16]) {
        self.queue.extend(samples);
        self.drop_excess();
    }

    /// Ajoute un paquet qui suit une perte : sa tête se fond dans la fin du précédent.
    pub fn push_after_gap(&mut self, samples: &[i16]) {
        let before = self.frames();
        self.queue.extend(samples);
        let is_safe = before >= self.first_editable() + SPLICE_FRAMES && samples.len() / self.channels >= SPLICE_FRAMES;
        if is_safe {
            self.remove_with_splice(before - SPLICE_FRAMES, SPLICE_FRAMES);
        }
        self.drop_excess();
    }

    /// Remplit `out` (échantillons entrelacés) : du son s'il y en a assez, du silence sinon.
    pub fn pull(&mut self, out: &mut [i16]) {
        let frames = out.len() / self.channels;
        self.block = self.block.max(frames);
        if self.is_filling {
            if self.frames() < self.target().max(CONTEXT_FRAMES) {
                out.fill(0);
                self.silent_frames += frames;
                return;
            }
            self.start_playing();
        }
        self.relax_margin(frames);
        self.follow_level();
        for index in 0..frames {
            if self.frames() < CONTEXT_FRAMES {
                self.fade_out(&mut out[index * self.channels..]);
                return self.stop_playing();
            }
            self.write_frame(&mut out[index * self.channels..(index + 1) * self.channels]);
            self.advance();
        }
    }

    pub fn stats(&self) -> AudioStats {
        let to_ms = |frames: f64| frames * 1000.0 / self.sample_rate;
        AudioStats {
            buffer_ms: to_ms(self.level.unwrap_or(self.frames() as f64)),
            target_ms: to_ms(self.target() as f64),
            drift_ppm: (self.ratio - 1.0) * 1e6,
            underruns: self.underruns,
            overflows: self.overflows,
            packets_lost: 0,
            output_ms: None,
        }
    }

    fn start_playing(&mut self) {
        let is_network_hiccup = self.has_played && (self.silent_frames as f64) < self.sample_rate * SHORT_GAP_SECONDS;
        if is_network_hiccup {
            self.underruns += 1;
            self.margin = (self.margin + self.margin_step).min(self.max_margin.max(self.margin));
            self.stable_frames = 0;
        }
        self.is_filling = false;
        self.has_played = true;
        self.silent_frames = 0;
        self.position = 0.0;
        self.level = None;
        self.fade_in_left = self.fade_len;
        self.repeat_first_frame();
    }

    /// L'interpolation lit une trame avant la position : la première est doublée pour être jouée.
    fn repeat_first_frame(&mut self) {
        for channel in (0..self.channels).rev() {
            let sample = self.queue[channel];
            self.queue.push_front(sample);
        }
    }

    fn stop_playing(&mut self) {
        self.is_filling = true;
        self.queue.clear();
        self.ratio = 1.0;
        self.level = None;
    }

    fn relax_margin(&mut self, frames: usize) {
        self.stable_frames += frames;
        if self.stable_frames as f64 >= self.sample_rate * RELAX_SECONDS {
            self.stable_frames = 0;
            let one_ms = (self.sample_rate / 1000.0) as usize;
            self.margin = self.margin.saturating_sub(one_ms).max(self.min_margin);
        }
    }

    /// Lisse le remplissage sur une seconde et en déduit la vitesse de lecture.
    fn follow_level(&mut self) {
        let frames = self.frames() as f64;
        let alpha = (self.block as f64 / (self.sample_rate * LEVEL_SMOOTHING_SECONDS)).min(1.0);
        let level = self.level.map_or(frames, |level| level + alpha * (frames - level));
        self.level = Some(level);
        let lead_ms = (level - self.target() as f64) * 1000.0 / self.sample_rate;
        self.ratio = reading_speed(lead_ms);
    }

    fn write_frame(&mut self, out: &mut [i16]) {
        let gain = 1.0 - self.fade_in_left as f32 / self.fade_len as f32;
        self.fade_in_left = self.fade_in_left.saturating_sub(1);
        let t = self.position as f32;
        for (channel, slot) in out.iter_mut().enumerate() {
            let sample = |frame: usize| f32::from(self.queue[frame * self.channels + channel]);
            let value = cubic(sample(0), sample(1), sample(2), sample(3), t);
            self.last_frame[channel] = value * gain;
            *slot = to_i16(value * gain);
        }
    }

    fn advance(&mut self) {
        self.position += self.ratio;
        let whole = self.position.floor();
        self.position -= whole;
        let samples = (whole as usize * self.channels).min(self.queue.len());
        self.queue.drain(..samples);
    }

    /// Fait décroître la dernière trame jouée jusqu'au silence, au lieu d'une coupure nette.
    fn fade_out(&self, out: &mut [i16]) {
        for (index, frame) in out.chunks_exact_mut(self.channels).enumerate() {
            let gain = (1.0 - (index + 1) as f32 / self.fade_len as f32).max(0.0);
            for (slot, last) in frame.iter_mut().zip(&self.last_frame) {
                *slot = to_i16(last * gain);
            }
        }
    }

    fn drop_excess(&mut self) {
        let frames = self.frames();
        if frames <= self.max() {
            return;
        }
        let excess = frames - self.target();
        self.overflows += 1;
        if self.is_filling {
            self.queue.drain(..excess * self.channels);
        } else {
            self.remove_with_splice(self.first_editable(), excess);
        }
    }

    /// Pendant la lecture, les trames sous la position servent encore à l'interpolation.
    fn first_editable(&self) -> usize {
        if self.is_filling { 0 } else { CONTEXT_FRAMES }
    }

    /// Retire `count` trames à partir de `at`, en fondant les suivantes dans celles retirées.
    fn remove_with_splice(&mut self, at: usize, count: usize) {
        let count = count.min(self.frames().saturating_sub(at));
        let fade = SPLICE_FRAMES.min(self.frames().saturating_sub(at + count));
        for frame in 0..fade {
            let weight = (frame + 1) as f32 / (fade + 1) as f32;
            for channel in 0..self.channels {
                let old = (at + frame) * self.channels + channel;
                let new = old + count * self.channels;
                let mixed = f32::from(self.queue[old]) * (1.0 - weight) + f32::from(self.queue[new]) * weight;
                self.queue[new] = to_i16(mixed);
            }
        }
        self.queue.drain(at * self.channels..(at + count) * self.channels);
    }
}

/// Vitesse de lecture relative pour une avance (ou un retard, négatif) sur la cible.
fn reading_speed(lead_ms: f64) -> f64 {
    1.0 + (lead_ms * DRIFT_PER_MS).clamp(-MAX_DRIFT, MAX_DRIFT)
}

/// Interpolation de Hermite (Catmull-Rom) entre `y1` (t = 0) et `y2` (t = 1).
fn cubic(y0: f32, y1: f32, y2: f32, y3: f32, t: f32) -> f32 {
    let c1 = 0.5 * (y2 - y0);
    let c2 = y0 - 2.5 * y1 + 2.0 * y2 - 0.5 * y3;
    let c3 = 0.5 * (y3 - y0) + 1.5 * (y1 - y2);
    ((c3 * t + c2) * t + c1) * t + y1
}

fn to_i16(value: f32) -> i16 {
    value.round().clamp(f32::from(i16::MIN), f32::from(i16::MAX)) as i16
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 1 trame = 1 ms : les tests comptent en millisecondes.
    fn config(margin_ms: u32, headroom_ms: u32) -> JitterConfig {
        JitterConfig {
            sample_rate: 1000,
            channels: 1,
            margin_ms,
            max_margin_ms: margin_ms + 20,
            margin_step_ms: 5,
            headroom_ms,
        }
    }

    fn ramp(range: std::ops::Range<i16>) -> Vec<i16> {
        range.map(|value| value * 100).collect()
    }

    fn pull(buffer: &mut JitterBuffer, frames: usize) -> Vec<i16> {
        let mut out = vec![9; frames];
        buffer.pull(&mut out);
        out
    }

    #[test]
    fn waits_for_target_before_playing() {
        let mut buffer = JitterBuffer::new(config(6, 100));
        buffer.push(&ramp(0..5));
        assert_eq!(pull(&mut buffer, 2), [0, 0]);
        buffer.push(&ramp(5..20));
        let out = pull(&mut buffer, 10);
        assert_eq!(out[0], 0, "le fondu d'entrée part du silence");
        assert_eq!(out[2..], ramp(2..10));
    }

    #[test]
    fn plays_every_sample_once_at_the_target() {
        let mut buffer = JitterBuffer::new(config(4, 100));
        pull(&mut buffer, 196);
        buffer.push(&[1000; 200]);
        let out = pull(&mut buffer, 196);
        assert!(out[2..].iter().all(|&sample| sample == 1000), "{out:?}");
        // Restent les quatre dernières, et la précédente pour l'interpolation.
        assert_eq!(buffer.frames(), 5);
    }

    #[test]
    fn underrun_fades_out_instead_of_cutting() {
        let mut buffer = JitterBuffer::new(config(4, 100));
        buffer.push(&[10_000; 16]);
        pull(&mut buffer, 12);
        let out = pull(&mut buffer, 12);
        assert_eq!(out[..3], [10_000, 10_000, 5000]);
        assert!(out[3..].iter().all(|&sample| sample == 0), "{out:?}");
    }

    #[test]
    fn short_underrun_is_counted_and_raises_the_target() {
        let mut buffer = JitterBuffer::new(config(4, 100));
        buffer.push(&[1; 16]);
        pull(&mut buffer, 12);
        pull(&mut buffer, 12);
        assert_eq!(buffer.target(), 16);
        buffer.push(&[1; 30]);
        pull(&mut buffer, 12);
        assert_eq!(buffer.stats().underruns, 1);
        assert_eq!(buffer.target(), 21);
    }

    #[test]
    fn margin_comes_back_down_after_a_stable_stretch() {
        let mut buffer = JitterBuffer::new(config(4, 1000));
        buffer.push(&[1; 16]);
        pull(&mut buffer, 12);
        pull(&mut buffer, 12);
        buffer.push(&[1; 30]);
        pull(&mut buffer, 12);
        assert_eq!(buffer.target(), 21);
        for _ in 0..(RELAX_SECONDS as usize * 1000 * 5 / 12 + 1) {
            buffer.push(&[1; 12]);
            pull(&mut buffer, 12);
        }
        assert_eq!(buffer.target(), 16);
        for _ in 0..(RELAX_SECONDS as usize * 1000 / 12 + 1) {
            buffer.push(&[1; 12]);
            pull(&mut buffer, 12);
        }
        assert_eq!(buffer.target(), 16, "jamais sous la marge de départ");
    }

    #[test]
    fn a_long_pause_is_not_an_underrun() {
        let mut buffer = JitterBuffer::new(config(4, 100));
        buffer.push(&[1; 16]);
        for _ in 0..30 {
            pull(&mut buffer, 12);
        }
        buffer.push(&[1; 30]);
        pull(&mut buffer, 12);
        assert_eq!(buffer.stats().underruns, 0);
        assert_eq!(buffer.target(), 16);
    }

    #[test]
    fn reads_faster_when_ahead_and_slower_when_behind() {
        assert!(reading_speed(2.0) > 1.0);
        assert!(reading_speed(-2.0) < 1.0);
        assert_eq!(reading_speed(0.0), 1.0);
        assert_eq!(reading_speed(1000.0), 1.0 + MAX_DRIFT);
        assert_eq!(reading_speed(-1000.0), 1.0 - MAX_DRIFT);
    }

    /// Sortie 48 kHz par blocs de 256 trames, hôte qui rend deux paquets toutes les 10 ms
    /// sur une horloge décalée de `pc_ppm`, pendant trois minutes simulées. Rend les
    /// statistiques finales et la dérive compensée en moyenne sur la dernière minute.
    fn simulate_drift(pc_ppm: f64) -> (AudioStats, f64) {
        let mut buffer = JitterBuffer::new(JitterConfig {
            sample_rate: 48_000,
            channels: 2,
            margin_ms: 12,
            max_margin_ms: 40,
            margin_step_ms: 4,
            headroom_ms: 30,
        });
        let mut out = vec![0; 256 * 2];
        let packet = vec![1000; 480];
        let mut pushed = 0.0f64;
        let mut drift_sum = 0.0;
        for block in 0..33_750u64 {
            let produced = (block + 1) as f64 * 256.0 * (1.0 + pc_ppm * 1e-6);
            while pushed + 480.0 <= produced {
                buffer.push(&packet);
                buffer.push(&packet);
                pushed += 480.0;
            }
            buffer.pull(&mut out);
            if block >= 33_750 - 11_250 {
                drift_sum += buffer.stats().drift_ppm;
            }
        }
        (buffer.stats(), drift_sum / 11_250.0)
    }

    #[test]
    fn clock_drift_settles_without_underrun_or_overflow() {
        for pc_ppm in [-100.0, 100.0] {
            let (stats, drift_ppm) = simulate_drift(pc_ppm);
            assert_eq!((stats.underruns, stats.overflows), (0, 0), "{pc_ppm} ppm : {stats:?}");
            assert!((drift_ppm - pc_ppm).abs() < 5.0, "{pc_ppm} ppm : {drift_ppm} ppm");
        }
    }

    #[test]
    fn overflow_keeps_the_newest_and_crossfades() {
        let mut buffer = JitterBuffer::new(config(4, 8));
        buffer.push(&[0; 6]);
        pull(&mut buffer, 1);
        buffer.push(&[5000; 200]);
        assert_eq!(buffer.stats().overflows, 1);
        assert_eq!(buffer.frames(), buffer.target());
    }

    #[test]
    fn packet_after_a_gap_blends_into_the_previous_one() {
        let mut buffer = JitterBuffer::new(config(4, 1000));
        buffer.push(&[0; 100]);
        pull(&mut buffer, 1);
        let before = buffer.frames();
        buffer.push_after_gap(&[6400; 100]);
        assert_eq!(buffer.frames(), before + 100 - SPLICE_FRAMES);
        let out = pull(&mut buffer, before + 2);
        let joint = &out[before - SPLICE_FRAMES - 2..before + 2];
        assert!(joint.windows(2).all(|pair| (pair[1] - pair[0]).abs() <= 200), "{joint:?}");
    }

    #[test]
    fn cubic_passes_through_its_points() {
        assert_eq!(cubic(1.0, 2.0, 3.0, 4.0, 0.0), 2.0);
        assert_eq!(cubic(1.0, 2.0, 3.0, 4.0, 1.0), 3.0);
        assert!((cubic(1.0, 2.0, 3.0, 4.0, 0.5) - 2.5).abs() < 1e-6);
    }
}
