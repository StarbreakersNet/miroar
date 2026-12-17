//! Ce qu'un système fournit au serveur : un flux d'images encodées, un flux de son.

use std::fmt;
use std::time::Duration;

use miroar_protocol::audio::AudioFormat;
use miroar_protocol::video::{SourceColor, VideoFormat};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MediaError {
    /// Capture impossible (écran absent, accès refusé, session verrouillée…).
    Capture(String),
    /// Encodeur absent ou format refusé.
    Encoder(String),
    Audio(String),
}

impl fmt::Display for MediaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Capture(detail) => write!(f, "capture : {detail}"),
            Self::Encoder(detail) => write!(f, "encodeur : {detail}"),
            Self::Audio(detail) => write!(f, "son : {detail}"),
        }
    }
}

impl std::error::Error for MediaError {}

pub struct EncodedFrame<'a> {
    pub data: &'a [u8],
    pub is_keyframe: bool,
    /// Horloge du serveur (`miroar_protocol::now_us`), au moment de la capture.
    pub capture_time_us: u64,
    /// QP moyen donné par l'encodeur : plus il est bas, plus l'image est fidèle.
    pub qp: Option<u32>,
}

/// Capture et encodage d'un écran, ensemble : sous Windows, la texture capturée va telle quelle à NVENC.
pub trait VideoStream: Send {
    /// Le format réellement produit : la définition est celle de l'écran capturé.
    fn format(&self) -> VideoFormat;

    fn source_color(&self) -> Option<SourceColor> {
        None
    }

    /// L'image suivante, ou `None` si l'écran n'a pas changé pendant `timeout`.
    fn next_frame(&mut self, timeout: Duration, force_keyframe: bool) -> Result<Option<EncodedFrame<'_>>, MediaError>;

    /// Images composées par le système sur l'écran depuis le dernier appel, encodées ou non.
    fn take_screen_frames(&mut self) -> Option<u32> {
        None
    }

    /// La capture et l'encodage passent devant les autres programmes sur la carte graphique.
    fn has_gpu_priority(&self) -> bool {
        false
    }
}

pub trait AudioStream: Send {
    fn format(&self) -> AudioFormat;

    /// Remplit `out` d'un paquet (`AudioFormat::samples_per_packet` échantillons entrelacés) ;
    /// rend l'instant de capture, ou `None` si rien n'est venu pendant `timeout`.
    fn next_packet(&mut self, out: &mut Vec<i16>, timeout: Duration) -> Result<Option<u64>, MediaError>;
}

pub trait MediaBackend: Send + Sync {
    /// `requested` : ce que le client demande, déjà ramené à ses capacités ; la définition
    /// réelle reste celle de l'écran.
    fn open_video(&self, requested: &VideoFormat) -> Result<Box<dyn VideoStream>, MediaError>;

    fn open_audio(&self) -> Result<Box<dyn AudioStream>, MediaError>;
}
