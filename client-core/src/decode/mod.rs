//! Décodage des images HEVC reçues.

#[cfg(target_os = "macos")]
pub mod videotoolbox;

use std::fmt;

use crate::reassembly::CompleteFrame;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecodeError {
    /// Décodage prévu à l'étape 2.
    NotImplemented,
    /// Il faut une image clé pour reprendre (perte de paquets).
    NeedKeyframe,
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotImplemented => write!(f, "pas encore disponible"),
            Self::NeedKeyframe => write!(f, "en attente d'une image clé"),
        }
    }
}

impl std::error::Error for DecodeError {}

/// Une image décodée, prête pour le rendu (étape 2 : un `CVPixelBuffer` adossé à une `IOSurface`).
pub struct DecodedFrame {
    pub frame_index: u32,
    pub capture_time_us: u64,
}

pub trait Decoder {
    fn decode(&mut self, frame: &CompleteFrame) -> Result<DecodedFrame, DecodeError>;
}
