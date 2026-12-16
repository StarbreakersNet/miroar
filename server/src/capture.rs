//! Capture de l'écran (étape 2 : DXGI Desktop Duplication, Windows Graphics Capture en secours).
//!
//! Les images restent dans une texture du GPU, passée telle quelle à NVENC.

use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureError {
    /// Capture prévue à l'étape 2.
    NotImplemented,
    UnsupportedPlatform,
}

impl fmt::Display for CaptureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotImplemented => write!(f, "pas encore disponible"),
            Self::UnsupportedPlatform => write!(f, "disponible seulement sous Windows"),
        }
    }
}

impl std::error::Error for CaptureError {}

/// Une image capturée : sa texture du GPU, et l'instant de la capture.
pub struct CapturedFrame {
    pub capture_time_us: u64,
}

pub trait FrameSource {
    /// Attend l'image suivante, ou rend la dernière si l'écran n'a pas changé.
    fn next_frame(&mut self) -> Result<CapturedFrame, CaptureError>;
}

#[cfg(windows)]
pub fn open(_display: u32) -> Result<Box<dyn FrameSource>, CaptureError> {
    Err(CaptureError::NotImplemented)
}

#[cfg(not(windows))]
pub fn open(_display: u32) -> Result<Box<dyn FrameSource>, CaptureError> {
    Err(CaptureError::UnsupportedPlatform)
}
