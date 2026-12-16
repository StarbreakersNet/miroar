//! Encodage NVENC (étape 2) : HEVC 4:4:4 10 bits, faible latence, sans B-frames.

use std::fmt;

use miroar_protocol::video::VideoFormat;

use crate::capture::CapturedFrame;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EncodeError {
    /// Encodage prévu à l'étape 2.
    NotImplemented,
    UnsupportedPlatform,
}

impl fmt::Display for EncodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotImplemented => write!(f, "pas encore disponible"),
            Self::UnsupportedPlatform => write!(f, "NVENC n'est disponible que sous Windows"),
        }
    }
}

impl std::error::Error for EncodeError {}

pub struct EncodedFrame {
    pub data: Vec<u8>,
    pub is_keyframe: bool,
    pub capture_time_us: u64,
}

pub trait Encoder {
    fn encode(&mut self, frame: &CapturedFrame) -> Result<EncodedFrame, EncodeError>;
    /// La prochaine image sera une image clé (client qui arrive, perte signalée).
    fn request_keyframe(&mut self);
}

#[cfg(windows)]
pub fn open(_format: &VideoFormat) -> Result<Box<dyn Encoder>, EncodeError> {
    Err(EncodeError::NotImplemented)
}

#[cfg(not(windows))]
pub fn open(_format: &VideoFormat) -> Result<Box<dyn Encoder>, EncodeError> {
    Err(EncodeError::UnsupportedPlatform)
}
