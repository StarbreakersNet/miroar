//! Son par CoreAudio : l'unité de sortie par défaut (AUHAL) convertit elle-même vers
//! le format de la sortie du Mac (fréquence, voies), et suit la sortie choisie dans
//! les réglages du système.
//!
//! `push` vient du thread de réception, le rendu du thread temps réel de CoreAudio :
//! le tampon de gigue est partagé sous un verrou tenu le temps d'une copie, sans
//! allocation ni journal côté rendu. La cible du tampon couvre le bloc que CoreAudio
//! demande (souvent 512 trames, 10,7 ms) plus une marge pour la gigue du réseau.

use std::sync::{Arc, Mutex};

use coreaudio::audio_unit::audio_format::LinearPcmFlags;
use coreaudio::audio_unit::render_callback::{self, data};
use coreaudio::audio_unit::{AudioUnit, Element, IOType, SampleFormat, Scope, StreamFormat};
use miroar_protocol::audio::AudioFormat;

use crate::jitter::{JitterBuffer, JitterConfig};
use crate::platform::{AudioOutput, OutputError};
use crate::stats::AudioStats;

/// Le PC rend son son par blocs d'environ 10 ms : la marge couvre un bloc en retard.
const MARGIN_MS: u32 = 15;
const MAX_MARGIN_MS: u32 = 50;
const MARGIN_STEP_MS: u32 = 5;
const HEADROOM_MS: u32 = 40;

type RenderArgs = render_callback::Args<data::Interleaved<i16>>;

struct CoreAudioOutput {
    buffer: Arc<Mutex<JitterBuffer>>,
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
    log::info!("son : sortie CoreAudio ouverte ({format:?})");
    Ok(Box::new(CoreAudioOutput { buffer, _unit: unit }))
}

impl CoreAudioOutput {
    fn lock(&self) -> std::sync::MutexGuard<'_, JitterBuffer> {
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
        Some(self.lock().stats())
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
