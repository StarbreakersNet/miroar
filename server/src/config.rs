//! Server settings: `miroar-server.toml` next to the executable, otherwise the defaults.

use std::fs;
use std::path::{Path, PathBuf};

use miroar_protocol::DEFAULT_PORT;
use serde::Deserialize;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, rename_all = "snake_case", deny_unknown_fields)]
pub struct ServerConfig {
    pub port: u16,
    /// Name shown to the client; defaults to the computer's name.
    pub name: Option<String>,
    /// Index of the captured display, in DXGI order.
    pub display: u32,
    /// Cap on the bitrate a client may ask for.
    pub max_bitrate_kbps: u32,
    /// Test pattern instead of the display and NVENC.
    pub test_pattern: bool,
    pub audio: bool,
    /// Announces the host on the local network, so that clients find it without its address.
    pub announce: bool,
    /// Downloads new versions and installs them when no client is watching.
    pub auto_update: bool,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            port: DEFAULT_PORT,
            name: None,
            display: 0,
            max_bitrate_kbps: 1_000_000,
            test_pattern: false,
            audio: true,
            announce: true,
            auto_update: true,
        }
    }
}

impl ServerConfig {
    pub fn load(path: &Path) -> Result<Self, String> {
        match fs::read_to_string(path) {
            Ok(text) => toml::from_str(&text).map_err(|error| format!("{}: {error}", path.display())),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(format!("{}: {error}", path.display())),
        }
    }

    pub fn default_path() -> PathBuf {
        std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(Path::to_path_buf))
            .unwrap_or_default()
            .join("miroar-server.toml")
    }

    pub fn display_name(&self) -> String {
        self.name.clone().unwrap_or_else(computer_name)
    }
}

fn computer_name() -> String {
    std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).unwrap_or_else(|_| "Host".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_partial_files() {
        let config: ServerConfig = toml::from_str("port = 5000\ntest_pattern = true").unwrap();
        assert_eq!(config.port, 5000);
        assert!(config.test_pattern);
        assert_eq!(config.display, 0);
    }

    #[test]
    fn rejects_unknown_keys() {
        assert!(toml::from_str::<ServerConfig>("prot = 5000").is_err());
    }

    #[test]
    fn missing_file_gives_defaults() {
        assert_eq!(ServerConfig::load(Path::new("/nonexistent/miroar.toml")), Ok(ServerConfig::default()));
    }
}
