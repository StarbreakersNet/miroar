//! Commands called by the front end (app/src/utils/clientCore.ts). Those of client mode relay the
//! client core; host mode has its own, in `host`.

use std::path::PathBuf;
use std::sync::Mutex;

use miroar_client_core::apps;
use miroar_client_core::capabilities;
use miroar_client_core::hosts;
use miroar_client_core::network::{self, NetworkInterface};
use miroar_client_core::protocol::capabilities::DecoderCapabilities;
use miroar_client_core::store::{ClientStore, HostEntry, StreamSettings};
use serde::Serialize;
use tauri::{AppHandle, Manager, State};

use crate::discovery::LocalNetwork;
use crate::host::HostState;
use crate::mode::AppMode;
use crate::session;
use crate::window_look;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    version: &'static str,
    mode: AppMode,
    os: &'static str,
    capabilities: DecoderCapabilities,
    default_settings: StreamSettings,
    log_dir: Option<PathBuf>,
    executable: Option<PathBuf>,
    has_backdrop: bool,
    has_title_bar: bool,
}

/// Error returned to the front end, which shows the translated text of `kind`.
#[derive(Debug, Clone, Serialize)]
pub struct CommandError {
    kind: String,
    message: String,
}

impl From<serde_json::Error> for CommandError {
    fn from(error: serde_json::Error) -> Self {
        Self::new("unknown", error)
    }
}

impl CommandError {
    pub fn new(kind: impl Into<String>, message: impl ToString) -> Self {
        Self { kind: kind.into(), message: message.to_string() }
    }

    pub fn kind(&self) -> &str {
        &self.kind
    }

    pub fn message(&self) -> &str {
        &self.message
    }
}

pub struct Store(Mutex<ClientStore>);

impl Store {
    pub fn open() -> Self {
        Self(Mutex::new(ClientStore::open(ClientStore::default_path())))
    }

    pub fn lock(&self) -> std::sync::MutexGuard<'_, ClientStore> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

#[tauri::command]
pub fn app_info(mode: State<'_, AppMode>, app: AppHandle) -> AppInfo {
    let host = app.try_state::<HostState>();
    AppInfo {
        version: env!("CARGO_PKG_VERSION"),
        mode: *mode,
        os: std::env::consts::OS,
        capabilities: capabilities::detect(),
        default_settings: StreamSettings::default(),
        log_dir: host.map_or_else(miroar_logging::dir, |host| host.log_dir()),
        executable: apps::own_executable(),
        has_backdrop: window_look::has_backdrop(),
        has_title_bar: window_look::has_title_bar(),
    }
}

#[tauri::command]
pub fn list_hosts(store: State<'_, Store>) -> Vec<HostEntry> {
    store.lock().hosts()
}

#[tauri::command]
pub fn add_host(
    name: String,
    address: String,
    server_id: Option<String>,
    store: State<'_, Store>,
) -> Result<Vec<HostEntry>, CommandError> {
    let address = hosts::parse_address(&address).map_err(|error| CommandError::new("invalidAddress", error))?;
    let mut store = store.lock();
    store.add_host(name.trim(), address, server_id.as_deref());
    Ok(store.hosts())
}

#[tauri::command]
pub fn remove_host(address: String, store: State<'_, Store>) -> Vec<HostEntry> {
    let mut store = store.lock();
    if let Ok(address) = hosts::parse_address(&address) {
        store.remove_host(address);
    }
    store.hosts()
}

/// `display`: a host display id; `None` goes back to the host's default display.
#[tauri::command]
pub fn choose_host_display(
    address: String,
    display: Option<String>,
    store: State<'_, Store>,
) -> Result<Vec<HostEntry>, CommandError> {
    let address = hosts::parse_address(&address).map_err(|error| CommandError::new("invalidAddress", error))?;
    let mut store = store.lock();
    store.choose_display(address, display);
    Ok(store.hosts())
}

#[tauri::command]
pub fn stream_settings(store: State<'_, Store>) -> StreamSettings {
    store.lock().settings()
}

#[tauri::command]
pub fn save_stream_settings(
    app: AppHandle,
    settings: StreamSettings,
    store: State<'_, Store>,
    network: State<'_, LocalNetwork>,
) {
    let interface = settings.network_interface.clone();
    let tuning = settings.window.desktop_tuning;
    store.lock().save_settings(settings);
    network.set_interface(interface);
    tauri::async_runtime::spawn_blocking(move || session::tune_desktop(&app, tuning));
}

#[tauri::command]
pub fn network_interfaces() -> Vec<NetworkInterface> {
    network::interfaces()
}
