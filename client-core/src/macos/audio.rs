//! Son par CoreAudio : l'unité de sortie par défaut (AUHAL) convertit elle-même vers
//! le format de la sortie du Mac (fréquence, voies), et suit la sortie choisie dans
//! les réglages du système.
//!
//! `push` vient du thread de réception, le rendu du thread temps réel de CoreAudio :
//! le tampon de gigue est partagé sous un verrou tenu le temps d'une copie, sans
//! allocation ni journal côté rendu. La cible du tampon couvre le bloc que CoreAudio
//! demande (souvent 512 trames, 10,7 ms) plus [`MARGIN_MS`] pour la gigue du réseau.

use std::sync::{Arc, Mutex};

use coreaudio::audio_unit::audio_format::LinearPcmFlags;
use coreaudio::audio_unit::render_callback::{self, data};
use coreaudio::audio_unit::{AudioUnit, Element, IOType, SampleFormat, Scope, StreamFormat};
use miroar_protocol::audio::AudioFormat;

use crate::jitter::JitterBuffer;
use crate::platform::{AudioOutput, OutputError};

/// Gigue du réseau absorbée en plus du bloc de rendu.
const MARGIN_MS: u32 = 10;
/// Avance tolérée au-delà de la cible avant de jeter le plus ancien (dérive des horloges, rafale).
const HEADROOM_MS: u32 = 30;

type RenderArgs = render_callback::Args<data::Interleaved<i16>>;

struct CoreAudioOutput {
    buffer: Arc<Mutex<JitterBuffer>>,
    _unit: AudioUnit,
}

pub fn create_output(format: &AudioFormat) -> Result<Box<dyn AudioOutput>, OutputError> {
    let margin = samples_for_ms(format, MARGIN_MS);
    let buffer = Arc::new(Mutex::new(JitterBuffer::new(margin, margin + samples_for_ms(format, HEADROOM_MS))));
    let unit =
        start_unit(format, buffer.clone()).map_err(|error| OutputError::Failed(format!("CoreAudio : {error}")))?;
    log::info!("son : sortie CoreAudio ouverte ({format:?})");
    Ok(Box::new(CoreAudioOutput { buffer, _unit: unit }))
}

impl AudioOutput for CoreAudioOutput {
    fn push(&mut self, samples: &[i16], _capture_time_us: u64) {
        self.buffer.lock().unwrap_or_else(|error| error.into_inner()).push(samples);
    }
}

impl Drop for CoreAudioOutput {
    fn drop(&mut self) {
        let buffer = self.buffer.lock().unwrap_or_else(|error| error.into_inner());
        log::info!("son : fermé ({} manques, {} échantillons jetés)", buffer.underruns, buffer.dropped);
    }
}

fn start_unit(format: &AudioFormat, buffer: Arc<Mutex<JitterBuffer>>) -> Result<AudioUnit, coreaudio::Error> {
    let mut unit = AudioUnit::new_uninitialized(IOType::DefaultOutput)?;
    unit.set_stream_format(stream_format(format), Scope::Input, Element::Output)?;
    let margin = samples_for_ms(format, MARGIN_MS);
    unit.set_render_callback(move |args: RenderArgs| {
        render(&buffer, args.data.buffer, margin);
        Ok(())
    })?;
    unit.initialize()?;
    unit.start()?;
    Ok(unit)
}

fn render(buffer: &Mutex<JitterBuffer>, out: &mut [i16], margin: usize) {
    let mut buffer = buffer.lock().unwrap_or_else(|error| error.into_inner());
    buffer.raise_target(out.len() + margin);
    buffer.pull(out);
}

fn stream_format(format: &AudioFormat) -> StreamFormat {
    StreamFormat {
        sample_rate: f64::from(format.sample_rate),
        sample_format: SampleFormat::I16,
        flags: LinearPcmFlags::IS_SIGNED_INTEGER | LinearPcmFlags::IS_PACKED,
        channels: u32::from(format.channels),
    }
}

fn samples_for_ms(format: &AudioFormat, ms: u32) -> usize {
    (format.sample_rate / 1000 * ms) as usize * usize::from(format.channels)
}
