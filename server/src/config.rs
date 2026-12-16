use std::net::{Ipv4Addr, SocketAddr};

use miroar_protocol::{DEFAULT_PORT, video::VideoFormat};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerConfig {
    pub listen: SocketAddr,
    /// Index de l'écran capturé, dans l'ordre de DXGI.
    pub display: u32,
    pub format: VideoFormat,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            listen: SocketAddr::from((Ipv4Addr::UNSPECIFIED, DEFAULT_PORT)),
            display: 0,
            format: VideoFormat::default(),
        }
    }
}
