//! Host mode: the app runs the Miroar server (miroar-server's `HostService`) and keeps it
//! running from the tray; the window shows its state, the pairing code and its settings.

mod autostart;
mod tray;

use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use miroar_client_core::protocol::control::HostStats;
use miroar_server::check::CheckReport;
use miroar_server::config::{ServerConfig, computer_name};
use miroar_server::control::HostEvents;
use miroar_server::network::{self, NetworkInterface};
use miroar_server::service::{HostService, HostStatus};
use miroar_server::store::ServerStore;
use miroar_update::{State as UpdateState, Updater};
use serde::{Deserialize, Serialize};
use tauri::{App, AppHandle, Emitter, Manager, State, UserAttentionType};

use crate::commands::CommandError;
use crate::{show_main_window, update};

pub use tray::TrayTexts;

/// Passed by the sign-in entry: the app starts in the tray, without its window.
pub const HIDDEN_ARG: &str = "--hidden";

const EVENT_PIN: &str = "host-pin";
const EVENT_PAIRING_ENDED: &str = "host-pairing-ended";
const EVENT_STATUS: &str = "host-status-changed";
const EVENT_STATS: &str = "host-stats";
const INSTALL_POLL: Duration = Duration::from_secs(30);

pub struct HostState {
    service: Arc<HostService>,
    events: Arc<WindowEvents>,
    tray: tray::Tray,
}

impl HostState {
    pub fn service(&self) -> &Arc<HostService> {
        &self.service
    }
}

/// Relays the server's events to the window, which may be hidden.
struct WindowEvents {
    app: AppHandle,
    /// Also kept here: a window whose page was not loaded yet missed the event.
    pin: Mutex<Option<String>>,
}

impl WindowEvents {
    fn pin(&self) -> MutexGuard<'_, Option<String>> {
        self.pin.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn emit<S: Serialize + Clone>(&self, event: &str, payload: S) {
        if let Err(error) = self.app.emit(event, payload) {
            log::warn!("Host event {event} lost: {error}");
        }
    }
}

impl HostEvents for WindowEvents {
    fn pin_shown(&self, pin: &str) {
        log::info!("Pairing requested: code shown in the window");
        *self.pin() = Some(pin.to_owned());
        self.emit(EVENT_PIN, pin);
        show_main_window(&self.app);
        // Windows keeps the focus on the app in use: the taskbar button flashes instead.
        if let Some(window) = self.app.get_webview_window("main") {
            let _ = window.request_user_attention(Some(UserAttentionType::Critical));
        }
    }

    fn pairing_ended(&self) {
        *self.pin() = None;
        self.emit(EVENT_PAIRING_ENDED, ());
    }

    fn status_changed(&self) {
        self.emit(EVENT_STATUS, ());
    }

    fn host_stats(&self, stats: &HostStats) {
        self.emit(EVENT_STATS, *stats);
    }
}

pub fn setup(app: &mut App) -> Result<(), String> {
    let config_path = ServerConfig::default_path();
    let is_first_run = config_path.as_deref().is_none_or(|path| !path.exists());
    let mut config = match config_path.as_deref() {
        Some(path) => ServerConfig::load_or_import(path).unwrap_or_else(|error| {
            log::error!("Unreadable host settings, using the defaults: {error}");
            ServerConfig::default()
        }),
        None => ServerConfig::default(),
    };
    // This file marks the first run: without it, the start at sign-in would come back at every start.
    if let Some(path) = config_path.as_deref()
        && !path.exists()
        && let Err(error) = config.save(path)
    {
        log::warn!("Cannot save the host settings: {error}");
    }
    config.test_pattern |= !cfg!(windows);
    let events = Arc::new(WindowEvents { app: app.handle().clone(), pin: Mutex::default() });
    let store = ServerStore::open(ServerStore::default_path());
    let service = HostService::start(config, config_path, store, events.clone())?;
    let tray = tray::Tray::create(app.handle()).map_err(|error| error.to_string())?;
    keep_start_at_login(is_first_run);
    app.manage(HostState { service: service.clone(), events, tray });
    let updater = app.state::<update::AppUpdater>().updater();
    start_auto_install(app.handle().clone(), service, updater);
    log::info!("Miroar host {} started", env!("CARGO_PKG_VERSION"));
    Ok(())
}

/// On by default from the first run: the host is there for clients without anyone opening it.
/// Enabling again rewrites the entry with this executable's path, in case it moved.
fn keep_start_at_login(is_first_run: bool) {
    if cfg!(debug_assertions) {
        return;
    }
    if (is_start_at_login() || is_first_run)
        && let Err(error) = autostart::set_enabled(true)
    {
        log::warn!("Cannot register the start at sign-in: {error}");
    }
}

fn is_start_at_login() -> bool {
    autostart::is_enabled().unwrap_or_else(|error| {
        log::warn!("Cannot read the start at sign-in: {error}");
        false
    })
}

/// A ready version installs as soon as no client is watching, if the settings allow it.
fn start_auto_install(app: AppHandle, service: Arc<HostService>, updater: Arc<Updater>) {
    if cfg!(debug_assertions) {
        return;
    }
    let _ = std::thread::Builder::new().name("miroar-update-install".into()).spawn(move || {
        loop {
            std::thread::sleep(INSTALL_POLL);
            let is_ready = matches!(updater.state(), UpdateState::Ready { .. });
            // A failure is logged by the updater, which then shows it in the settings.
            if is_ready && service.settings().auto_update && service.server().reserve() {
                let _ = install_update(&app, &service, &updater);
            }
        }
    });
}

/// The host must already be reserved (`Server::reserve`): no client arrives during the install.
pub fn install_update(app: &AppHandle, service: &HostService, updater: &Updater) -> Result<(), CommandError> {
    match updater.install() {
        Ok(target) => {
            let is_visible = app.get_webview_window("main").and_then(|window| window.is_visible().ok());
            let args = if is_visible == Some(true) { vec![] } else { vec![HIDDEN_ARG.into()] };
            update::relaunch(app, target, args);
            Ok(())
        }
        Err(error) => {
            service.server().end_reservation();
            Err(CommandError::new("updateFailed", error))
        }
    }
}

/// Settings page: the server's settings, plus the start at sign-in.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HostSettings {
    /// Empty: the computer's name.
    name: String,
    port: u16,
    max_bitrate_kbps: u32,
    audio: bool,
    announce: bool,
    /// `None`: every network interface.
    interface: Option<String>,
    auto_update: bool,
    test_pattern: bool,
    start_at_login: bool,
    /// Read only: what an empty `name` stands for.
    #[serde(default)]
    computer_name: String,
}

impl HostSettings {
    /// `current` keeps what the page does not show: the default display, chosen by the client.
    fn into_config(self, current: ServerConfig) -> ServerConfig {
        let name = self.name.trim();
        ServerConfig {
            port: self.port,
            name: (!name.is_empty()).then(|| name.to_owned()),
            max_bitrate_kbps: self.max_bitrate_kbps,
            test_pattern: self.test_pattern,
            audio: self.audio,
            announce: self.announce,
            interface: self.interface,
            auto_update: self.auto_update,
            ..current
        }
    }
}

fn settings_of(host: &HostState) -> HostSettings {
    HostSettings { start_at_login: is_start_at_login(), ..settings_from(host.service.settings()) }
}

fn settings_from(config: ServerConfig) -> HostSettings {
    HostSettings {
        name: config.name.unwrap_or_default(),
        port: config.port,
        max_bitrate_kbps: config.max_bitrate_kbps,
        audio: config.audio,
        announce: config.announce,
        interface: config.interface,
        auto_update: config.auto_update,
        test_pattern: config.test_pattern,
        start_at_login: true,
        computer_name: computer_name(),
    }
}

#[tauri::command]
pub fn host_network_interfaces() -> Vec<NetworkInterface> {
    network::interfaces()
}

#[tauri::command]
pub fn host_status(host: State<'_, HostState>) -> HostStatus {
    host.service.status()
}

/// The pairing code a client waits for, if any.
#[tauri::command]
pub fn host_pin(host: State<'_, HostState>) -> Option<String> {
    host.events.pin().clone()
}

#[tauri::command]
pub fn host_settings(host: State<'_, HostState>) -> HostSettings {
    settings_of(&host)
}

/// What the settings page shows after "Default values", before it is saved.
#[tauri::command]
pub fn host_default_settings() -> HostSettings {
    settings_from(ServerConfig::default())
}

#[tauri::command]
pub fn save_host_settings(settings: HostSettings, host: State<'_, HostState>) -> Result<HostSettings, CommandError> {
    let start_at_login = settings.start_at_login;
    host.service
        .apply_settings(settings.into_config(host.service.settings()))
        .map_err(|error| CommandError::new("saveFailed", error))?;
    if is_start_at_login() != start_at_login {
        autostart::set_enabled(start_at_login).map_err(|error| CommandError::new("startAtLoginFailed", error))?;
    }
    Ok(settings_of(&host))
}

#[tauri::command]
pub fn host_retry_listening(host: State<'_, HostState>) {
    host.service.retry_listening();
}

#[tauri::command]
pub fn host_forget_client(id: String, host: State<'_, HostState>) {
    host.service.forget_client(&id);
}

#[tauri::command]
pub async fn host_check(app: AppHandle) -> Result<CheckReport, CommandError> {
    let service = app.state::<HostState>().service.clone();
    tauri::async_runtime::spawn_blocking(move || service.check())
        .await
        .map_err(|error| CommandError::new("unknown", error))?
        .ok_or_else(|| CommandError::new("hostBusy", "a client is watching"))
}

#[tauri::command]
pub fn set_tray_texts(texts: TrayTexts, host: State<'_, HostState>) {
    host.tray.set_texts(&texts);
}
