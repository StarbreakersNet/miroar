//! Son par CoreAudio : l'unité de sortie par défaut (AUHAL) convertit elle-même vers
//! le format de la sortie du Mac (fréquence, voies), et suit la sortie choisie dans
//! les réglages du système.
//!
//! `push` vient du thread de réception, le rendu du thread temps réel de CoreAudio :
//! le tampon de gigue est partagé sous un verrou tenu le temps d'une copie, sans
//! allocation ni journal côté rendu. La cible du tampon couvre le bloc que CoreAudio
//! demande plus une marge pour la gigue du réseau. Le bloc est ramené à
//! [`IO_FRAMES`] (5,3 ms) au lieu des 512 trames par défaut : chaque trame de
//! bloc compte deux fois, dans la cible et dans la sortie.

use std::ffi::c_void;
use std::ptr::{NonNull, null};
use std::sync::{Arc, Mutex, MutexGuard};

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

/// Le PC rend son son par blocs de 10 ms : la marge couvre la moitié d'un bloc et un peu de gigue.
const MARGIN_MS: u32 = 12;
const MAX_MARGIN_MS: u32 = 40;
const MARGIN_STEP_MS: u32 = 4;
const HEADROOM_MS: u32 = 30;
const IO_FRAMES: u32 = 256;

type RenderArgs = render_callback::Args<data::Interleaved<i16>>;

struct CoreAudioOutput {
    buffer: Arc<Mutex<JitterBuffer>>,
    output_ms: Option<f64>,
    _unit: AudioUnit,
}

pub fn create_output(format: &AudioFormat) -> Result<Box<dyn AudioOutput>, OutputError> {
    let buffer = Arc::new(Mutex::new(JitterBuffer::new(JitterConfig {
        sample_rate: format.sample_rate,
        channels: usize::from(format.channels),
        margin_ms: MARGIN_MS,
        max_margin_ms: MAX_MARGIN_MS,
        margin_step_ms: MARGIN_STEP_MS,
        headroom_ms: HEADROOM_MS,
    })));
    let unit =
        start_unit(format, buffer.clone()).map_err(|error| OutputError::Failed(format!("CoreAudio : {error}")))?;
    let output_ms = get_default_device_id(false).and_then(output_latency_ms);
    let latency = output_ms.map_or_else(|| "inconnue".to_owned(), |ms| format!("{ms:.1} ms"));
    log::info!("son : sortie CoreAudio ouverte ({format:?}), latence de la sortie {latency}");
    Ok(Box::new(CoreAudioOutput { buffer, output_ms, _unit: unit }))
}

impl CoreAudioOutput {
    fn lock(&self) -> MutexGuard<'_, JitterBuffer> {
        self.buffer.lock().unwrap_or_else(|error| error.into_inner())
    }
}

impl AudioOutput for CoreAudioOutput {
    fn push(&mut self, samples: &[i16], _capture_time_us: u64, follows_loss: bool) {
        let mut buffer = self.lock();
        if follows_loss {
            buffer.push_after_gap(samples);
        } else {
            buffer.push(samples);
        }
    }

    fn stats(&self) -> Option<AudioStats> {
        Some(AudioStats { output_ms: self.output_ms, ..self.lock().stats() })
    }
}

impl Drop for CoreAudioOutput {
    fn drop(&mut self) {
        let stats = self.lock().stats();
        log::info!(
            "son : fermé ({} manques, {} trop-pleins, cible {:.1} ms, dérive {:+.0} ppm)",
            stats.underruns,
            stats.overflows,
            stats.target_ms,
            stats.drift_ppm
        );
    }
}

fn start_unit(format: &AudioFormat, buffer: Arc<Mutex<JitterBuffer>>) -> Result<AudioUnit, coreaudio::Error> {
    let mut unit = AudioUnit::new_uninitialized(IOType::DefaultOutput)?;
    unit.set_stream_format(stream_format(format), Scope::Input, Element::Output)?;
    if let Err(error) =
        unit.set_property(kAudioDevicePropertyBufferFrameSize, Scope::Global, Element::Output, Some(&IO_FRAMES))
    {
        log::warn!("son : bloc de {IO_FRAMES} trames refusé, bloc par défaut : {error}");
    }
    unit.set_render_callback(move |args: RenderArgs| {
        buffer.lock().unwrap_or_else(|error| error.into_inner()).pull(args.data.buffer);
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

/// Ce que la sortie ajoute après le rendu : bloc d'entrée-sortie, latence du pilote et marge
/// de sécurité. Le traitement interne de l'écran ou des enceintes n'y est pas.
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
    // SAFETY: `address`, `size` et `value` vivent le temps de l'appel ; `size` est celle de `T`,
    // le type que CoreAudio rend pour ce sélecteur.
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
