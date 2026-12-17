//! One app per system: host mode on Windows, client mode elsewhere.

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum AppMode {
    Host,
    Client,
}

impl AppMode {
    /// Development builds accept `MIROAR_MODE=host` or `client`, to work on either side on any
    /// system (the host then shows the test pattern outside Windows).
    pub fn detect() -> Self {
        if cfg!(debug_assertions) {
            match std::env::var("MIROAR_MODE").as_deref() {
                Ok("host") => return Self::Host,
                Ok("client") => return Self::Client,
                _ => {}
            }
        }
        if cfg!(windows) { Self::Host } else { Self::Client }
    }
}
