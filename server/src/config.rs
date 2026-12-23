//! Host settings: `host.toml` (see [`HostPaths`]), written by the app, otherwise the defaults.

use std::fs;
use std::path::{Path, PathBuf};

use miroar_protocol::DEFAULT_PORT;
use serde::{Deserialize, Serialize};

use crate::store::{Sealing, set_aside};

/// The host's files: in the user's folders (`%APPDATA%\Miroar`), or in the computer's
/// (`%ProgramData%\Miroar`) when the host starts with Windows, as the system, before any sign-in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostPaths {
    pub config: PathBuf,
    pub store: PathBuf,
    pub logs: Option<PathBuf>,
    /// How the app's window reaches the host started with Windows (see the app's `agent_api`).
    pub api: PathBuf,
    pub sealing: Sealing,
}

impl HostPaths {
    pub fn user() -> Option<Self> {
        let dir = dirs::config_dir()?.join("Miroar");
        Some(Self::in_dir(&dir, miroar_logging::default_dir(), Sealing::User))
    }

    pub fn machine() -> Self {
        let dir = machine_dir();
        Self::in_dir(&dir, Some(dir.join("logs")), Sealing::Machine)
    }

    fn in_dir(dir: &Path, logs: Option<PathBuf>, sealing: Sealing) -> Self {
        Self {
            config: dir.join("host.toml"),
            store: dir.join("server.json"),
            logs,
            api: dir.join("agent.json"),
            sealing,
        }
    }
}

/// `%ProgramData%\Miroar`; elsewhere than on Windows (development), a folder of the user's.
pub fn machine_dir() -> PathBuf {
    if cfg!(windows) {
        std::env::var_os("ProgramData").map_or_else(|| PathBuf::from(r"C:\ProgramData"), PathBuf::from).join("Miroar")
    } else {
        dirs::data_local_dir().unwrap_or_else(std::env::temp_dir).join("Miroar").join("machine")
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "snake_case")]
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
    /// Name of the network interface clients must come through, and the only one announced on;
    /// `None`: all of them.
    pub interface: Option<String>,
    /// Downloads new versions and installs them when no client is watching.
    pub auto_update: bool,
    /// `stable`, `beta` or `alpha`; `None`: the channel of the installed version.
    pub update_channel: Option<String>,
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
            interface: None,
            auto_update: true,
            update_channel: None,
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

    /// Like `load`; without that file, the console server's `miroar-server.toml` next to the
    /// executable is copied there once, so its settings carry over to the app.
    pub fn load_or_import(path: &Path) -> Result<Self, String> {
        if path.exists() {
            return Self::load(path);
        }
        let Some(legacy) = legacy_path().filter(|legacy| legacy.exists()) else {
            return Ok(Self::default());
        };
        let config = Self::load(&legacy)?;
        log::info!("Settings imported from {}", legacy.display());
        config.save(path)?;
        Ok(config)
    }

    /// The defaults, once the settings turned out to be unreadable: their file is kept aside.
    pub fn after_error(path: &Path, error: &str) -> Self {
        log::error!("Unreadable host settings, using the defaults: {error}");
        if path.exists() {
            set_aside(path);
        }
        Self::default()
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        let text = toml::to_string_pretty(self).map_err(|error| error.to_string())?;
        path.parent()
            .map_or(Ok(()), fs::create_dir_all)
            .and_then(|()| fs::write(path, text))
            .map_err(|error| format!("{}: {error}", path.display()))
    }

    pub fn default_path() -> Option<PathBuf> {
        HostPaths::user().map(|paths| paths.config)
    }

    pub fn display_name(&self) -> String {
        self.name.clone().filter(|name| !name.trim().is_empty()).unwrap_or_else(computer_name)
    }
}

fn legacy_path() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    Some(exe.parent()?.join("miroar-server.toml"))
}

/// The device name shown in the system settings; `COMPUTERNAME` would give the NetBIOS name,
/// upper-cased and cut at 15 characters.
pub fn computer_name() -> String {
    whoami::devicename()
        .ok()
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "Host".to_owned())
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
    fn ignores_the_keys_of_a_newer_version() {
        let config: ServerConfig = toml::from_str("port = 5000\nlater = true").unwrap();
        assert_eq!(config, ServerConfig { port: 5000, ..ServerConfig::default() });
    }

    #[test]
    fn unreadable_settings_are_kept_aside() {
        let dir = std::env::temp_dir().join(format!("miroar-config-kept-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("host.toml");
        fs::write(&path, "port = \"later\"").unwrap();
        let error = ServerConfig::load(&path).unwrap_err();
        assert_eq!(ServerConfig::after_error(&path, &error), ServerConfig::default());
        assert!(!path.exists());
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn saved_settings_read_back() {
        let path = std::env::temp_dir().join(format!("miroar-config-{}.toml", std::process::id()));
        let config = ServerConfig {
            port: 5000,
            name: Some("Salon".into()),
            audio: false,
            interface: Some("Ethernet 2".into()),
            ..ServerConfig::default()
        };
        config.save(&path).unwrap();
        assert_eq!(ServerConfig::load(&path), Ok(config));
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn missing_file_gives_defaults() {
        assert_eq!(ServerConfig::load(Path::new("/nonexistent/miroar.toml")), Ok(ServerConfig::default()));
    }
}
