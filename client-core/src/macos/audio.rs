//! Audio through CoreAudio: the default output unit (AUHAL) converts by itself to
//! the Mac output's format (sample rate, channels), and follows the output chosen in
//! the system settings.
//!
//! `push` comes from the receive thread, rendering from CoreAudio's real-time thread:
//! the jitter buffer is shared under a lock held for the length of a copy, with no
//! allocation or logging on the render side. The buffer target covers the block CoreAudio
//! asks for plus a margin for network jitter. The block is pinned at [`IO_FRAMES`]
//! (10.7 ms, the macOS default) so another app sharing the device cannot shrink it.

use std::ffi::c_void;
use std::ptr::{NonNull, null};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Instant;

use coreaudio::audio_unit::audio_format::LinearPcmFlags;
use coreaudio::audio_unit::macos_helpers::get_default_device_id;
use coreaudio::audio_unit::render_callback::{self, data};
use coreaudio::audio_unit::{AudioUnit, Element, IOType, SampleFormat, Scope, StreamFormat};
use miroar_protocol::audio::AudioFormat;
use objc2_core_audio::{
    AudioDeviceID, AudioObjectGetPropertyData, AudioObjectPropertyAddress, AudioObjectPropertyScope,
    AudioObjectPropertySelector, kAudioDevicePropertyBufferFrameSize, kAudioDevicePropertyLatency,
    kAudioDevicePropertyNominalSampleRate, kAudioDevicePropertySafetyOffset, kAudioObjectPropertyElementMain,
    kAudioObjectPropertyScopeGlobal, kAudioObjectPropertyScopeOutput,
};

use crate::jitter::{JitterBuffer, JitterConfig};
use crate::platform::{AudioOutput, OutputError};
use crate::stats::AudioStats;

/// Starts safe, then follows the measured jitter. The host delivers its audio in 10 ms
/// blocks: even on a quiet network, the level dips by about half a block.
const MARGIN_MS: u32 = 20;
const MIN_MARGIN_MS: u32 = 10;
const MAX_MARGIN_MS: u32 = 60;
const MARGIN_STEP_MS: u32 = 5;
const HEADROOM_MS: u32 = 60;
const IO_FRAMES: u32 = 512;

type RenderArgs = render_callback::Args<data::Interleaved<i16>>;

/// The stream window's volume, as `f32` bits: one stream plays at a time.
static GAIN: AtomicU32 = AtomicU32::new(0x3F80_0000);

/// From 0 (silent) to 1 (the host's level); applies at once, to the next streams too.
pub fn set_gain(gain: f32) {
    GAIN.store(gain.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
}

fn apply_gain(samples: &mut [i16]) {
    let gain = f32::from_bits(GAIN.load(Ordering::Relaxed));
    if gain < 1.0 {
        for sample in samples {
            // Truncation is intended: the product stays within i16 since the gain is at most 1.
            *sample = (f32::from(*sample) * gain) as i16;
        }
    }
}

struct CoreAudioOutput {
    buffer: Arc<Mutex<JitterBuffer>>,
    output_ms: Option<f64>,
    last_arrival: Option<Instant>,
    arrival_gap: MaxGap,
    render_gap: Arc<MaxGap>,
    _unit: AudioUnit,
}

/// Longest wait between two events since it was last read, in microseconds.
#[derive(Default)]
struct MaxGap(AtomicU64);

impl MaxGap {
    fn record(&self, last: &mut Option<Instant>) {
        let now = Instant::now();
        if let Some(previous) = last.replace(now) {
            let gap = u64::try_from(now.duration_since(previous).as_micros()).unwrap_or(u64::MAX);
            self.0.fetch_max(gap, Ordering::Relaxed);
        }
    }

    fn take_ms(&self) -> Option<f64> {
        let gap = self.0.swap(0, Ordering::Relaxed);
        (gap > 0).then_some(gap as f64 / 1000.0)
    }
}

pub fn create_output(format: &AudioFormat) -> Result<Box<dyn AudioOutput>, OutputError> {
    let buffer = Arc::new(Mutex::new(JitterBuffer::new(JitterConfig {
        sample_rate: format.sample_rate,
        channels: usize::from(format.channels),
        margin_ms: MARGIN_MS,
        min_margin_ms: MIN_MARGIN_MS,
        max_margin_ms: MAX_MARGIN_MS,
        margin_step_ms: MARGIN_STEP_MS,
        headroom_ms: HEADROOM_MS,
    })));
    let render_gap = Arc::new(MaxGap::default());
    let unit = start_unit(format, buffer.clone(), render_gap.clone())
        .map_err(|error| OutputError::Failed(format!("CoreAudio: {error}")))?;
    let output_ms = get_default_device_id(false).and_then(output_latency_ms);
    let latency = output_ms.map_or_else(|| "unknown".to_owned(), |ms| format!("{ms:.1} ms"));
    log::info!("Audio output opened ({format:?}), output latency {latency}");
    Ok(Box::new(CoreAudioOutput {
        buffer,
        output_ms,
        last_arrival: None,
        arrival_gap: MaxGap::default(),
        render_gap,
        _unit: unit,
    }))
}

impl CoreAudioOutput {
    fn lock(&self) -> MutexGuard<'_, JitterBuffer> {
        self.buffer.lock().unwrap_or_else(|error| error.into_inner())
    }
}

impl AudioOutput for CoreAudioOutput {
    fn push(&mut self, samples: &[i16], _capture_time_us: u64, lost_packets: u32) {
        self.arrival_gap.record(&mut self.last_arrival);
        let mut buffer = self.lock();
        if lost_packets == 0 {
            buffer.push(samples);
        } else {
            buffer.push_after_loss(samples, lost_packets);
        }
    }

    fn stats(&self) -> Option<AudioStats> {
        Some(AudioStats {
            output_ms: self.output_ms,
            arrival_gap_ms: self.arrival_gap.take_ms(),
            render_gap_ms: self.render_gap.take_ms(),
            ..self.lock().stats()
        })
    }
}

impl Drop for CoreAudioOutput {
    fn drop(&mut self) {
        let stats = self.lock().stats();
        log::info!(
            "Audio output closed ({} underruns, {} overflows, target {:.1} ms, drift {:+.0} ppm)",
            stats.underruns,
            stats.overflows,
            stats.target_ms,
            stats.drift_ppm
        );
    }
}

fn start_unit(
    format: &AudioFormat,
    buffer: Arc<Mutex<JitterBuffer>>,
    render_gap: Arc<MaxGap>,
) -> Result<AudioUnit, coreaudio::Error> {
    let mut unit = AudioUnit::new_uninitialized(IOType::DefaultOutput)?;
    unit.set_stream_format(stream_format(format), Scope::Input, Element::Output)?;
    if let Err(error) =
        unit.set_property(kAudioDevicePropertyBufferFrameSize, Scope::Global, Element::Output, Some(&IO_FRAMES))
    {
        log::warn!("Audio I/O size of {IO_FRAMES} frames refused, using default: {error}");
    }
    let mut last_render = None;
    unit.set_render_callback(move |args: RenderArgs| {
        render_gap.record(&mut last_render);
        buffer.lock().unwrap_or_else(|error| error.into_inner()).pull(args.data.buffer);
        apply_gain(args.data.buffer);
        Ok(())
    })?;
    unit.initialize()?;
    unit.start()?;
    Ok(unit)
}

fn stream_format(format: &AudioFormat) -> StreamFormat {
    StreamFormat {
        sample_rate: f64::from(format.sample_rate),
        sample_format: SampleFormat::I16,
        flags: LinearPcmFlags::IS_SIGNED_INTEGER | LinearPcmFlags::IS_PACKED,
        channels: u32::from(format.channels),
    }
}

/// What the output adds after rendering: I/O block, driver latency and safety
/// margin. The display's or speakers' internal processing is not included.
fn output_latency_ms(device: AudioDeviceID) -> Option<f64> {
    let rate = device_property::<f64>(device, kAudioDevicePropertyNominalSampleRate, kAudioObjectPropertyScopeGlobal)?;
    let block = device_property::<u32>(device, kAudioDevicePropertyBufferFrameSize, kAudioObjectPropertyScopeGlobal)?;
    let latency = device_property::<u32>(device, kAudioDevicePropertyLatency, kAudioObjectPropertyScopeOutput)?;
    let safety = device_property::<u32>(device, kAudioDevicePropertySafetyOffset, kAudioObjectPropertyScopeOutput)?;
    (rate > 0.0).then(|| f64::from(block + latency + safety) * 1000.0 / rate)
}

fn device_property<T: Default>(
    device: AudioDeviceID,
    selector: AudioObjectPropertySelector,
    scope: AudioObjectPropertyScope,
) -> Option<T> {
    let address =
        AudioObjectPropertyAddress { mSelector: selector, mScope: scope, mElement: kAudioObjectPropertyElementMain };
    let mut value = T::default();
    let size = size_of::<T>() as u32;
    // SAFETY: `address`, `size` and `value` live for the call; `size` is that of `T`,
    // the type CoreAudio returns for this selector.
    let status = unsafe {
        AudioObjectGetPropertyData(
            device,
            NonNull::from(&address),
            0,
            null(),
            NonNull::from(&size),
            NonNull::from(&mut value).cast::<c_void>(),
        )
    };
    (status == 0).then_some(value)
}
