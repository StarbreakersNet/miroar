//! Ce qu'un système fournit au client : afficher les images, jouer le son.

use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

use miroar_protocol::audio::AudioFormat;
use miroar_protocol::fec::CompleteFrame;
use miroar_protocol::video::{SourceColor, VideoFormat};
use serde::{Deserialize, Serialize};

use crate::stats::{AudioStats, StreamStats};

/// Présentation de la fenêtre du flux. `Borderless` sert à poser un flux ultra-large
/// (3840 × 1080) sur une partie de l'écran sans barre de titre : seul le flux est visible.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WindowMode {
    #[default]
    Windowed,
    Borderless,
    Fullscreen,
}

/// Où poser la fenêtre sur l'écran du client (hors plein écran).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WindowPlacement {
    #[default]
    Center,
    TopHalf,
    BottomHalf,
    /// Where the user last left the window; centered the first time.
    Remembered,
}

/// Peak luminance announced to the client's tone mapping when the host display does not report one.
pub const DEFAULT_HDR_PEAK_NITS: u16 = 1000;

/// How an HDR stream is shown on the client.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HdrRendering {
    /// The PQ signal goes to the system untouched, as a native HDR video player does.
    #[default]
    Native,
    /// The host's SDR white becomes the client's white: the host desktop matches the client's UI.
    DesktopWhite,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowOptions {
    pub mode: WindowMode,
    pub placement: WindowPlacement,
    /// Statistiques incrustées dans un coin du flux.
    pub show_stats: bool,
    #[serde(default)]
    pub hdr_rendering: HdrRendering,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OutputError {
    /// Le décodeur ne peut pas continuer sans image clé (perte, début du flux).
    NeedKeyframe,
    /// Format refusé par le décodeur, fenêtre impossible à créer…
    Failed(String),
}

impl fmt::Display for OutputError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NeedKeyframe => write!(f, "waiting for a keyframe"),
            Self::Failed(detail) => write!(f, "{detail}"),
        }
    }
}

impl std::error::Error for OutputError {}

/// Ce que la sortie vidéo a fait depuis le dernier relevé.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct OutputCounts {
    pub decoded: u64,
    /// Durée moyenne du décodage.
    pub decode_ms: Option<f64>,
    pub presented: u64,
    /// Fréquence maximale de l'écran où s'affiche le flux.
    pub display_hz: Option<u32>,
}

/// Décodage et affichage. Appelé depuis le thread de réception : `submit` rend la main vite.
pub trait VideoOutput: Send {
    fn submit(&mut self, frame: &CompleteFrame) -> Result<(), OutputError>;

    /// `None` si le système ne compte rien.
    fn take_counts(&mut self) -> Option<OutputCounts> {
        None
    }

    fn show_stats(&mut self, _stats: &StreamStats) {}

    /// L'utilisateur a fermé la fenêtre du flux.
    fn is_closed(&self) -> bool {
        false
    }
}

pub trait AudioOutput: Send {
    /// Échantillons entrelacés, `capture_time_us` sur l'horloge du serveur ; `follows_loss`
    /// quand des paquets manquent juste avant celui-ci.
    fn push(&mut self, samples: &[i16], capture_time_us: u64, follows_loss: bool);

    fn stats(&self) -> Option<AudioStats> {
        None
    }
}

pub trait Platform: Send + Sync {
    /// `color` : l'état de l'écran de l'hôte, s'il est connu.
    fn create_video(
        &self,
        format: &VideoFormat,
        color: Option<&SourceColor>,
        window: &WindowOptions,
    ) -> Result<Box<dyn VideoOutput>, OutputError>;

    fn create_audio(&self, format: &AudioFormat) -> Result<Box<dyn AudioOutput>, OutputError>;
}

/// Plateforme sans écran ni son : compte ce qu'elle reçoit. Pour les tests, et partout où
/// aucune plateforme native n'existe encore.
#[derive(Default, Clone)]
pub struct NullPlatform {
    pub frames: Arc<AtomicU64>,
    pub keyframes: Arc<AtomicU64>,
    pub audio_samples: Arc<AtomicUsize>,
    /// Numéro porté par la dernière image de mire reçue (ses 8 premiers octets).
    pub last_pattern_index: Arc<AtomicU64>,
}

struct NullVideo(NullPlatform);

impl VideoOutput for NullVideo {
    fn submit(&mut self, frame: &CompleteFrame) -> Result<(), OutputError> {
        self.0.frames.fetch_add(1, Ordering::Relaxed);
        if frame.is_keyframe {
            self.0.keyframes.fetch_add(1, Ordering::Relaxed);
        }
        if let Some(index) = frame.data.first_chunk::<8>() {
            self.0.last_pattern_index.store(u64::from_be_bytes(*index), Ordering::Relaxed);
        }
        Ok(())
    }
}

struct NullAudio(NullPlatform);

impl AudioOutput for NullAudio {
    fn push(&mut self, samples: &[i16], _capture_time_us: u64, _follows_loss: bool) {
        self.0.audio_samples.fetch_add(samples.len(), Ordering::Relaxed);
    }
}

impl Platform for NullPlatform {
    fn create_video(
        &self,
        _format: &VideoFormat,
        _color: Option<&SourceColor>,
        _window: &WindowOptions,
    ) -> Result<Box<dyn VideoOutput>, OutputError> {
        Ok(Box::new(NullVideo(self.clone())))
    }

    fn create_audio(&self, _format: &AudioFormat) -> Result<Box<dyn AudioOutput>, OutputError> {
        Ok(Box::new(NullAudio(self.clone())))
    }
}
