//! Audio jitter buffer: absorbs irregular arrivals and clock drift.
//!
//! The network pushes audio at the pace of the host's clock, the output pulls it at
//! the pace of the client's: the two never tick at exactly the same
//! frequency (a few tens of ppm apart). Without correction, the buffer
//! drains or overflows after a few minutes. The buffer therefore aims at a
//! fill level (`target`) and reads slightly faster or slower (at most
//! [`MAX_DRIFT`]) to get back to it, with cubic interpolation.
//!
//! A hard cut in a waveform is heard as a click: every break
//! (underrun, overflow, lost packet) goes through a fade or a crossfade
//! of about a millisecond.
//!
//! A short loss is filled with the audio just before it, repeated: without
//! this fill, each lost packet would take its length out of the buffer, faster
//! than the drift correction puts it back, until an underrun.
//!
//! The margin above the output block follows the measured jitter (see
//! [`MarginControl`]): it rises as soon as the level dips close to empty, and
//! only comes down slowly, after minutes without a deep dip. A margin probed
//! by underruns would crackle each time it is probed.

use std::collections::VecDeque;

use crate::stats::AudioStats;

/// Frames read around the position: two before, two after (cubic interpolation).
const CONTEXT_FRAMES: usize = 4;
/// Crossfade at a break: 64 frames, 1.3 ms at 48 kHz.
const SPLICE_FRAMES: usize = 64;
const FADE_SECONDS: f64 = 0.002;
/// Read speed offset per millisecond away from the target: 1 ms ahead reads 100 ppm faster.
const DRIFT_PER_MS: f64 = 100e-6;
/// 1000 ppm: 1.7 cents of pitch, inaudible, and ten times the drift of common clocks.
pub const MAX_DRIFT: f64 = 1e-3;
/// Far ahead of the target (audio held back somewhere, then delivered at once), reading
/// speeds up further rather than dropping audio: 5000 ppm, 8.6 cents, for a few seconds.
const CATCH_UP_FROM_MS: f64 = 10.0;
const CATCH_UP_PER_MS: f64 = 200e-6;
pub const MAX_CATCH_UP: f64 = 5e-3;
const LEVEL_SMOOTHING_SECONDS: f64 = 1.0;
/// Longest loss filled in: beyond, the buffer has emptied anyway and refills.
const MAX_CONCEALED_SECONDS: f64 = 0.04;
/// The fill repeats at most this much of the audio before the loss.
const CONCEAL_PERIOD_SECONDS: f64 = 0.01;
/// The fill keeps its level this long, then fades out: a waveform repeated longer buzzes.
const CONCEAL_HOLD_SECONDS: f64 = 0.01;
const CONCEAL_FADE_SECONDS: f64 = 0.02;
/// A shorter silence after an underrun is a network delay, not a pause in the audio.
const SHORT_GAP_SECONDS: f64 = 0.2;
/// The deepest dip of each window is kept for [`HISTORY_WINDOWS`] windows: two minutes.
pub const WINDOW_SECONDS: f64 = 10.0;
const HISTORY_WINDOWS: usize = 12;
/// Kept above the deepest recent dip.
const SAFETY_MS: f64 = 3.0;
/// No lowering after an underrun for one minute, doubled at each new underrun, up to ten.
const HOLD_WINDOWS: usize = 6;
const MAX_HOLD_WINDOWS: usize = 60;

#[derive(Debug, Clone, Copy)]
pub struct JitterConfig {
    pub sample_rate: u32,
    pub channels: usize,
    /// Margin above the block the output pulls on each render, at the start.
    pub margin_ms: u32,
    pub min_margin_ms: u32,
    pub max_margin_ms: u32,
    /// Added on each underrun.
    pub margin_step_ms: u32,
    /// Lead tolerated beyond the target before dropping the oldest.
    pub headroom_ms: u32,
}

pub struct JitterBuffer {
    queue: VecDeque<i16>,
    channels: usize,
    sample_rate: f64,
    block: usize,
    margin: MarginControl,
    headroom: usize,
    is_filling: bool,
    has_played: bool,
    silent_frames: usize,
    position: f64,
    ratio: f64,
    level: Option<f64>,
    fade_len: usize,
    fade_in_left: usize,
    max_concealed: usize,
    conceal_period: usize,
    conceal_hold: usize,
    conceal_fade: usize,
    last_frame: Vec<f32>,
    underruns: u64,
    overflows: u64,
}

impl JitterBuffer {
    pub fn new(config: JitterConfig) -> Self {
        let frames = |ms: u32| (u64::from(config.sample_rate) * u64::from(ms) / 1000) as usize;
        let seconds = |seconds: f64| (f64::from(config.sample_rate) * seconds) as usize;
        let channels = config.channels.max(1);
        let capacity = frames(config.max_margin_ms + config.headroom_ms + 250) * channels;
        Self {
            queue: VecDeque::with_capacity(capacity),
            channels,
            sample_rate: f64::from(config.sample_rate),
            block: 0,
            margin: MarginControl::new(&config),
            headroom: frames(config.headroom_ms),
            is_filling: true,
            has_played: false,
            silent_frames: 0,
            position: 0.0,
            ratio: 1.0,
            level: None,
            fade_len: ((f64::from(config.sample_rate) * FADE_SECONDS) as usize).max(1),
            fade_in_left: 0,
            max_concealed: seconds(MAX_CONCEALED_SECONDS),
            conceal_period: seconds(CONCEAL_PERIOD_SECONDS),
            conceal_hold: seconds(CONCEAL_HOLD_SECONDS),
            conceal_fade: seconds(CONCEAL_FADE_SECONDS).max(1),
            last_frame: vec![0.0; channels],
            underruns: 0,
            overflows: 0,
        }
    }

    pub fn frames(&self) -> usize {
        self.queue.len() / self.channels
    }

    /// Target in frames: the largest block pulled by the output, plus the margin.
    pub fn target(&self) -> usize {
        self.block + self.margin.frames()
    }

    fn max(&self) -> usize {
        self.target() + self.headroom
    }

    pub fn push(&mut self, samples: &[i16]) {
        self.queue.extend(samples);
        self.drop_excess();
    }

    /// Adds a packet that follows `lost_packets` missing packets of the same length: a
    /// short loss is filled in first, then the packet's head fades into what precedes it.
    pub fn push_after_loss(&mut self, samples: &[i16], lost_packets: u32) {
        let lost_frames = (samples.len() / self.channels).saturating_mul(lost_packets as usize);
        if lost_frames <= self.max_concealed {
            self.conceal(lost_frames + SPLICE_FRAMES);
        }
        let before = self.frames();
        self.queue.extend(samples);
        let is_safe = before >= self.first_editable() + SPLICE_FRAMES && samples.len() / self.channels >= SPLICE_FRAMES;
        if is_safe {
            self.remove_with_splice(before - SPLICE_FRAMES, SPLICE_FRAMES);
        }
        self.drop_excess();
    }

    /// Fills `out` (interleaved samples): audio if there is enough, silence otherwise.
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
        self.follow_level();
        self.track_dip(frames);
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
            ..AudioStats::default()
        }
    }

    fn start_playing(&mut self) {
        let is_network_hiccup = self.has_played && (self.silent_frames as f64) < self.sample_rate * SHORT_GAP_SECONDS;
        if is_network_hiccup {
            self.underruns += 1;
            self.margin.raise_after_underrun();
        }
        self.is_filling = false;
        self.has_played = true;
        self.silent_frames = 0;
        self.position = 0.0;
        self.level = None;
        self.fade_in_left = self.fade_len;
        self.repeat_first_frame();
    }

    /// Interpolation reads one frame before the position: the first one is doubled to be played.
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

    /// How far below its smoothed level the buffer is right before this pull.
    fn track_dip(&mut self, frames: usize) {
        let level = self.level.unwrap_or_default();
        self.margin.record(frames, level - self.frames() as f64);
    }

    /// Smooths the fill level over one second and derives the read speed from it.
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

    /// Fades the last played frame down to silence, instead of a hard cut.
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

    /// While reading, frames below the position are still used for interpolation.
    fn first_editable(&self) -> usize {
        if self.is_filling { 0 } else { CONTEXT_FRAMES }
    }

    /// Appends `count` frames repeating the end of the queue, crossfaded at each
    /// repetition, at full level for [`CONCEAL_HOLD_SECONDS`] then fading out.
    fn conceal(&mut self, count: usize) {
        let available = self.frames().saturating_sub(self.first_editable() + SPLICE_FRAMES);
        let period = available.min(self.conceal_period);
        if period < SPLICE_FRAMES {
            return;
        }
        let start = self.frames();
        while self.frames() < start + count {
            let len = self.frames();
            for index in (len - period - SPLICE_FRAMES) * self.channels..len * self.channels {
                let sample = self.queue[index];
                self.queue.push_back(sample);
            }
            self.remove_with_splice(len - SPLICE_FRAMES, SPLICE_FRAMES);
        }
        self.queue.truncate((start + count) * self.channels);
        for frame in 0..count {
            let faded = frame.saturating_sub(self.conceal_hold);
            let gain = 1.0 - (faded as f32 / self.conceal_fade as f32).min(1.0);
            for channel in 0..self.channels {
                let index = (start + frame) * self.channels + channel;
                self.queue[index] = to_i16(f32::from(self.queue[index]) * gain);
            }
        }
    }

    /// Removes `count` frames starting at `at`, fading the following ones into the removed ones.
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

/// Margin of the buffer above the output block, in frames.
///
/// Before an underrun, the level dips below its average by as much as the
/// jitter: the margin needed is the deepest recent dip plus [`SAFETY_MS`].
/// It rises at the end of the window that measured a deeper dip, but comes
/// down by one millisecond per window at most, once the whole history
/// allows it. An underrun (a dip deeper than the margin, which can't be
/// measured) raises it by a step and freezes it for a while.
struct MarginControl {
    frames: usize,
    min: usize,
    max: usize,
    step: usize,
    one_ms: usize,
    safety: f64,
    window_len: usize,
    window_frames: usize,
    window_dip: f64,
    dips: VecDeque<f64>,
    hold_windows: usize,
    next_hold: usize,
}

impl MarginControl {
    fn new(config: &JitterConfig) -> Self {
        let rate = f64::from(config.sample_rate);
        let frames = |ms: u32| (rate * f64::from(ms) / 1000.0) as usize;
        let min = frames(config.min_margin_ms);
        let max = frames(config.max_margin_ms).max(min);
        Self {
            frames: frames(config.margin_ms).clamp(min, max),
            min,
            max,
            step: frames(config.margin_step_ms),
            one_ms: frames(1).max(1),
            safety: rate * SAFETY_MS / 1000.0,
            window_len: (rate * WINDOW_SECONDS) as usize,
            window_frames: 0,
            window_dip: 0.0,
            dips: VecDeque::with_capacity(HISTORY_WINDOWS + 1),
            hold_windows: 0,
            next_hold: HOLD_WINDOWS,
        }
    }

    fn frames(&self) -> usize {
        self.frames
    }

    fn record(&mut self, pulled: usize, dip: f64) {
        self.window_dip = self.window_dip.max(dip);
        self.window_frames += pulled;
        if self.window_frames >= self.window_len {
            self.close_window();
        }
    }

    fn close_window(&mut self) {
        self.dips.push_back(self.window_dip);
        if self.dips.len() > HISTORY_WINDOWS {
            self.dips.pop_front();
        }
        self.window_frames = 0;
        self.window_dip = 0.0;
        let deepest = self.dips.iter().copied().fold(0.0, f64::max);
        let needed = ((deepest + self.safety).ceil() as usize).clamp(self.min, self.max);
        if needed > self.frames {
            self.frames = needed;
        } else if self.hold_windows > 0 {
            self.hold_windows -= 1;
        } else if needed < self.frames && self.dips.len() == HISTORY_WINDOWS {
            self.frames = (self.frames - self.one_ms).max(needed);
        }
    }

    fn raise_after_underrun(&mut self) {
        self.frames = (self.frames + self.step).min(self.max);
        self.hold_windows = self.next_hold;
        self.next_hold = (self.next_hold * 2).min(MAX_HOLD_WINDOWS);
    }
}

/// Relative read speed for a lead (or a lag, negative) on the target.
fn reading_speed(lead_ms: f64) -> f64 {
    let drift = (lead_ms * DRIFT_PER_MS).clamp(-MAX_DRIFT, MAX_DRIFT);
    let catch_up = ((lead_ms - CATCH_UP_FROM_MS).max(0.0) * CATCH_UP_PER_MS).min(MAX_CATCH_UP - MAX_DRIFT);
    1.0 + drift + catch_up
}

/// Hermite (Catmull-Rom) interpolation between `y1` (t = 0) and `y2` (t = 1).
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

    /// 1 frame = 1 ms: tests count in milliseconds.
    fn config(margin_ms: u32, headroom_ms: u32) -> JitterConfig {
        JitterConfig {
            sample_rate: 1000,
            channels: 1,
            margin_ms,
            min_margin_ms: margin_ms,
            max_margin_ms: margin_ms + 20,
            margin_step_ms: 5,
            headroom_ms,
        }
    }

    fn adaptive(margin_ms: u32, min_margin_ms: u32) -> JitterBuffer {
        JitterBuffer::new(JitterConfig { min_margin_ms, max_margin_ms: 60, ..config(margin_ms, 1000) })
    }

    /// Plays `seconds` of 1 kHz audio by blocks of `block` frames; every `period` blocks,
    /// one arrives a block late, then two together.
    fn stream(buffer: &mut JitterBuffer, seconds: usize, block: usize, period: usize) {
        let mut late = false;
        for index in 0..seconds * 1000 / block {
            if period > 0 && index % period == 0 {
                late = true;
            } else {
                let count = if late { 2 } else { 1 };
                buffer.push(&vec![1; block * count]);
                late = false;
            }
            pull(buffer, block);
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
        assert_eq!(out[0], 0, "the fade-in starts from silence");
        assert_eq!(out[2..], ramp(2..10));
    }

    #[test]
    fn plays_every_sample_once_at_the_target() {
        let mut buffer = JitterBuffer::new(config(4, 100));
        pull(&mut buffer, 196);
        buffer.push(&[1000; 200]);
        let out = pull(&mut buffer, 196);
        assert!(out[2..].iter().all(|&sample| sample == 1000), "{out:?}");
        // The last four remain, plus the previous one for interpolation.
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
    fn steady_stream_comes_down_to_the_floor_slowly() {
        let mut buffer = adaptive(20, 2);
        buffer.push(&[1; 40]);
        stream(&mut buffer, 100, 12, 0);
        assert_eq!(buffer.target(), 32, "nothing lowered before two minutes of history");
        stream(&mut buffer, 300, 12, 0);
        let margin = buffer.target() - 12;
        assert!((3..=4).contains(&margin), "deepest dip close to 0, plus 3 ms of safety: {margin}");
        assert_eq!(buffer.stats().underruns, 0);
    }

    #[test]
    fn margin_settles_just_above_the_measured_jitter() {
        let mut buffer = adaptive(20, 2);
        buffer.push(&[1; 40]);
        stream(&mut buffer, 600, 12, 10);
        let margin = buffer.target() - 12;
        assert_eq!(buffer.stats().underruns, 0);
        assert!((15..=17).contains(&margin), "{margin}");
    }

    #[test]
    fn a_deeper_dip_raises_the_margin_at_the_end_of_its_window() {
        let mut margin = MarginControl::new(&JitterConfig { min_margin_ms: 2, max_margin_ms: 60, ..config(5, 100) });
        margin.record(5000, 1.0);
        assert_eq!(margin.frames(), 5);
        margin.record(5000, 9.0);
        assert_eq!(margin.frames(), 9 + 3);
    }

    #[test]
    fn an_underrun_freezes_the_margin_for_a_while() {
        let mut buffer = adaptive(4, 2);
        buffer.push(&[1; 16]);
        pull(&mut buffer, 12);
        pull(&mut buffer, 12);
        buffer.push(&[1; 30]);
        stream(&mut buffer, 100, 12, 0);
        assert_eq!(buffer.stats().underruns, 1);
        // The dip measured right before the underrun (12 ms) is kept, plus 3 ms of safety.
        assert_eq!(buffer.target(), 12 + 15);
        stream(&mut buffer, 400, 12, 0);
        assert!(buffer.target() <= 12 + 4, "{}", buffer.target());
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
        assert!((reading_speed(CATCH_UP_FROM_MS) - (1.0 + MAX_DRIFT)).abs() < 1e-12);
        assert!(reading_speed(20.0) > 1.0 + MAX_DRIFT);
        assert!((reading_speed(1000.0) - (1.0 + MAX_CATCH_UP)).abs() < 1e-12);
        assert_eq!(reading_speed(-1000.0), 1.0 - MAX_DRIFT);
    }

    struct Scenario {
        pc_ppm: f64,
        min_margin_ms: u32,
        seconds: u64,
        /// A delivery held back by `stall_ms` every `stall_every_s` seconds (0: never).
        stall_every_s: u64,
        stall_ms: u64,
        /// One packet in `lose_every` never arrives (0: none).
        lose_every: u64,
    }

    /// 48 kHz output in 512-frame blocks, host delivering two packets every 10 ms on
    /// a clock offset by `pc_ppm`. Returns the final statistics and the compensated
    /// drift averaged over the last third.
    fn simulate(scenario: &Scenario) -> (AudioStats, f64) {
        const BLOCK: u64 = 512;
        let mut buffer = JitterBuffer::new(JitterConfig {
            sample_rate: 48_000,
            channels: 2,
            margin_ms: 20,
            min_margin_ms: scenario.min_margin_ms,
            max_margin_ms: 60,
            margin_step_ms: 5,
            headroom_ms: 30,
        });
        let mut out = vec![0; BLOCK as usize * 2];
        let packet = vec![1000; 480];
        let blocks = scenario.seconds * 48_000 / BLOCK;
        let stall_period = scenario.stall_every_s * 48_000 / BLOCK;
        let stall_blocks = (scenario.stall_ms * 48 / BLOCK).max(1);
        let (mut pushed, mut drift_sum) = (0.0f64, 0.0);
        let (mut sent, mut lost) = (0u64, 0u32);
        for block in 0..blocks {
            let is_stalled = stall_period > 0 && block % stall_period >= stall_period - stall_blocks;
            let produced = (block + 1) as f64 * BLOCK as f64 * (1.0 + scenario.pc_ppm * 1e-6);
            while !is_stalled && pushed + 240.0 <= produced {
                sent += 1;
                if scenario.lose_every > 0 && sent % scenario.lose_every == 0 {
                    lost += 1;
                } else if lost > 0 {
                    buffer.push_after_loss(&packet, lost);
                    lost = 0;
                } else {
                    buffer.push(&packet);
                }
                pushed += 240.0;
            }
            buffer.pull(&mut out);
            if block >= blocks * 2 / 3 {
                drift_sum += buffer.stats().drift_ppm;
            }
        }
        (buffer.stats(), drift_sum / (blocks - blocks * 2 / 3) as f64)
    }

    #[test]
    fn clock_drift_settles_without_underrun_or_overflow() {
        for pc_ppm in [-100.0, 100.0] {
            let scenario =
                Scenario { pc_ppm, min_margin_ms: 20, seconds: 180, stall_every_s: 0, stall_ms: 0, lose_every: 0 };
            let (stats, drift_ppm) = simulate(&scenario);
            assert_eq!((stats.underruns, stats.overflows), (0, 0), "{pc_ppm} ppm : {stats:?}");
            assert!((drift_ppm - pc_ppm).abs() < 5.0, "{pc_ppm} ppm : {drift_ppm} ppm");
        }
    }

    #[test]
    fn steady_network_settles_low() {
        let scenario =
            Scenario { pc_ppm: 50.0, min_margin_ms: 8, seconds: 600, stall_every_s: 0, stall_ms: 0, lose_every: 0 };
        let (stats, _) = simulate(&scenario);
        assert_eq!((stats.underruns, stats.overflows), (0, 0), "{stats:?}");
        assert!(stats.target_ms < 25.0, "{stats:?}");
    }

    #[test]
    fn recurring_stalls_cost_at_most_one_underrun() {
        let scenario =
            Scenario { pc_ppm: -50.0, min_margin_ms: 8, seconds: 900, stall_every_s: 37, stall_ms: 30, lose_every: 0 };
        let (stats, _) = simulate(&scenario);
        assert!(stats.underruns <= 1, "{stats:?}");
        assert!(stats.target_ms < 60.0, "{stats:?}");
    }

    #[test]
    fn scattered_losses_do_not_drain_the_buffer() {
        let scenario =
            Scenario { pc_ppm: -50.0, min_margin_ms: 10, seconds: 600, stall_every_s: 0, stall_ms: 0, lose_every: 250 };
        let (stats, drift_ppm) = simulate(&scenario);
        assert!(stats.underruns <= 2, "{stats:?}");
        assert!(drift_ppm.abs() < 200.0, "{drift_ppm} ppm");
        assert!(stats.target_ms < 30.0, "{stats:?}");
    }

    fn sine(frames: std::ops::Range<usize>) -> Vec<i16> {
        frames
            .flat_map(|frame| {
                let value = (8000.0 * (frame as f64 * 440.0 * std::f64::consts::TAU / 48_000.0).sin()) as i16;
                [value, value]
            })
            .collect()
    }

    #[test]
    fn a_lost_packet_is_filled_smoothly_without_losing_its_length() {
        let mut buffer = JitterBuffer::new(JitterConfig {
            sample_rate: 48_000,
            channels: 2,
            margin_ms: 20,
            min_margin_ms: 20,
            max_margin_ms: 60,
            margin_step_ms: 5,
            headroom_ms: 60,
        });
        buffer.push(&sine(0..1440));
        let mut out = vec![0; 2 * 240];
        buffer.pull(&mut out);
        let before = buffer.frames();
        buffer.push_after_loss(&sine(1680..1920), 1);
        assert_eq!(buffer.frames(), before + 480);
        let mut out = vec![0; 2 * buffer.frames()];
        buffer.pull(&mut out);
        let largest_step = out.windows(4).step_by(2).map(|pair| (pair[2] - pair[0]).abs()).max();
        assert!(largest_step < Some(800), "{largest_step:?}");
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
        buffer.push_after_loss(&[6400; 100], u32::MAX);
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
