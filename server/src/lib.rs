//! Serveur de Miroar.
//!
//! La chaîne : [`capture`] (DXGI Desktop Duplication, texture GPU) → [`encode`]
//! (NVENC, HEVC 4:4:4 10 bits, sans copie vers la mémoire centrale) →
//! [`transport`] (fragments UDP). La capture et l'encodage n'existent que sous
//! Windows ; le reste du crate compile partout, pour les tests et la CI.

pub mod capture;
pub mod config;
pub mod encode;
pub mod transport;

use std::fmt;

use config::ServerConfig;

#[derive(Debug)]
pub enum ServerError {
    Capture(capture::CaptureError),
    Encode(encode::EncodeError),
    Network(std::io::Error),
}

impl fmt::Display for ServerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Capture(error) => write!(f, "capture : {error}"),
            Self::Encode(error) => write!(f, "encodage : {error}"),
            Self::Network(error) => write!(f, "réseau : {error}"),
        }
    }
}

impl std::error::Error for ServerError {}

pub fn run(config: &ServerConfig) -> Result<(), ServerError> {
    let _source = capture::open(config.display).map_err(ServerError::Capture)?;
    let _encoder = encode::open(&config.format).map_err(ServerError::Encode)?;
    Ok(())
}
