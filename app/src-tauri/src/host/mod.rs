//! Host mode: the app runs the Miroar server (miroar-server's `HostService`) and keeps it
//! running from the tray; the window shows its state, the pairing code and its settings. When the
//! host starts with Windows, the server runs in the service's agent instead (`agent`, `boot`), and
//! the window drives it through `link`.

mod agent;
pub mod agent_api;
mod autostart;
pub mod boot;
mod installation;
mod link;
mod start_mode;
mod tray;

use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::Duration;

use miroar_client_core::protocol::control::{HostStats, HostUpdate};
use miroar_client_core::protocol::logs::{LogPage, LogQuery};
use miroar_server::config::{HostPaths, ServerConfig, computer_name};
use miroar_server::control::{HostEvents, HostUpdates};
use miroar_server::network::{self, NetworkInterface};
use miroar_server::service::{HostService, HostStatus};
use miroar_server::store::ServerStore;
use miroar_update::{Channel, Updater};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{App, AppHandle, Emitter, Manager, State, UserAttentionType};

use self::agent_api::{Event, Reply, Request};
use self::link::AgentLink;
use self::start_mode::StartMode;
use crate::commands::CommandError;
use crate::{show_main_window, update};

pub use tray::TrayTexts;

/// Own files: larger pages than those going over the network.
pub const LOCAL_LOG_PAGE: usize = 128 * 1024;

/// Passed by the sign-in entry: the app starts in the tray, without its window.
pub const HIDDEN_ARG: &str = "--hidden";

const EVENT_PIN: &str = "host-pin";
const EVENT_PAIRING_ENDED: &str = "host-pairing-ended";
const EVENT_STATUS: &str = "host-status-changed";
const EVENT_STATS: &str = "host-stats";
const INSTALL_POLL: Duration = Duration::from_secs(30);

/// Where the server runs: in this app, or in the agent of the start with Windows.
enum Control {
    Local(Arc<HostService>),
    Agent(AgentLink),
}

pub struct HostState {
    control: Control,
    events: Arc<WindowEvents>,
    tray: tray::Tray,
}

impl HostState {
    /// `None` when the host started with Windows: the server is in the agent.
    pub fn service(&self) -> Option<&Arc<HostService>> {
        match &self.control {
            Control::Local(service) => Some(service),
            Control::Agent(_) => None,
        }
    }

    fn agent(&self) -> Option<&AgentLink> {
        match &self.control {
            Control::Local(_) => None,
            Control::Agent(link) => Some(link),
        }
    }

    fn config(&self) -> Result<ServerConfig, CommandError> {
        match &self.control {
            Control::Local(service) => Ok(service.settings()),
            Control::Agent(link) => match link.call(&Request::Settings) {
                Ok(Reply::Settings { settings }) => Ok(settings),
                Ok(other) => Err(unexpected(&other)),
                Err(error) => Err(CommandError::new("serviceUnreachable", error)),
            },
        }
    }

    fn apply(&self, config: ServerConfig) -> Result<(), CommandError> {
        match &self.control {
            Control::Local(service) => {
                service.apply_settings(config).map_err(|error| CommandError::new("saveFailed", error))
            }
            Control::Agent(link) => link.run(&Request::ApplySettings { settings: config }),
        }
    }

    pub fn read_logs(&self, query: LogQuery) -> Result<LogPage, CommandError> {
        match &self.control {
            Control::Local(_) => Ok(miroar_logging::read(&query, LOCAL_LOG_PAGE)),
            Control::Agent(link) => match link.call(&Request::ReadLogs { query }) {
                Ok(Reply::Logs { page }) => Ok(page),
                Ok(other) => Err(unexpected(&other)),
                Err(error) => Err(CommandError::new("serviceUnreachable", error)),
            },
        }
    }

    /// The agent's update state replaces the window's: the agent installs updates.
    pub fn update_request(&self, request: &Request) -> Option<Result<Value, CommandError>> {
        let link = self.agent()?;
        Some(match link.call(request) {
            Ok(Reply::Value { value }) => Ok(value),
            Ok(Reply::Done) => Ok(Value::Null),
            Ok(Reply::Failed { kind, message }) => Err(CommandError::new(kind, message)),
            Ok(other) => Err(unexpected(&other)),
            Err(error) => Err(CommandError::new("serviceUnreachable", error)),
        })
    }

    pub fn log_dir(&self) -> Option<PathBuf> {
        match &self.control {
            Control::Local(_) => miroar_logging::dir(),
            Control::Agent(_) => HostPaths::machine().logs,
        }
    }
}

fn unexpected(reply: &Reply) -> CommandError {
    CommandError::new("unknown", format!("unexpected reply {reply:?}"))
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

    /// An event of the agent, as if this app's own server had sent it.
    fn deliver(&self, event: Event) {
        match event {
            Event::Pin { pin } => self.pin_shown(&pin),
            Event::PairingEnded => self.pairing_ended(),
            Event::StatusChanged => self.status_changed(),
            Event::Stats { stats } => self.host_stats(&stats),
            Event::Update { info } => self.emit(update::EVENT_STATE, info),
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
    let events = Arc::new(WindowEvents { app: app.handle().clone(), pin: Mutex::default() });
    let control = if boot::is_installed() {
        let link = AgentLink::new();
        link.start_events(app.handle().clone(), events.clone());
        Control::Agent(link)
    } else {
        Control::Local(start_local(app, events.clone())?)
    };
    let tray = tray::Tray::create(app.handle()).map_err(|error| error.to_string())?;
    let is_started_with_windows = matches!(control, Control::Agent(_));
    app.manage(HostState { control, events, tray });
    if !cfg!(debug_assertions)
        && let Err(error) = installation::record_version()
    {
        log::warn!("Cannot update the version in the installed apps: {error}");
    }
    log::info!("Miroar host {} started (started with Windows: {is_started_with_windows})", env!("CARGO_PKG_VERSION"));
    Ok(())
}

fn start_local(app: &App, events: Arc<WindowEvents>) -> Result<Arc<HostService>, String> {
    let config_path = ServerConfig::default_path();
    let is_first_run = config_path.as_deref().is_none_or(|path| !path.exists());
    let mut config = match config_path.as_deref() {
        Some(path) => {
            ServerConfig::load_or_import(path).unwrap_or_else(|error| ServerConfig::after_error(path, &error))
        }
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
    let store = ServerStore::open(ServerStore::default_path());
    let service = HostService::start(config, config_path, store, events)?;
    keep_start_at_login(is_first_run);
    let updater = app.state::<update::AppUpdater>().updater();
    restore_channel(&service, &updater);
    let updates =
        LocalUpdates { app: app.handle().clone(), service: Arc::downgrade(&service), updater: updater.clone() };
    service.server().set_updates(Arc::new(updates));
    start_auto_install(app.handle().clone(), service.clone(), updater);
    Ok(service)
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

pub(crate) fn restore_channel(service: &Arc<HostService>, updater: &Updater) {
    let saved = service.settings().update_channel;
    update::restore_channel(updater, saved.as_deref(), |channel| {
        if let Err(error) = save_channel(service, channel) {
            log::warn!("Cannot save the update channel: {error}");
        }
    });
}

fn save_channel(service: &Arc<HostService>, channel: &str) -> Result<(), String> {
    service.apply_settings(ServerConfig { update_channel: Some(channel.to_owned()), ..service.settings() })
}

pub fn follow_channel(service: &Arc<HostService>, updater: &Arc<Updater>, channel: Channel) -> Result<(), String> {
    save_channel(service, channel.name())?;
    updater.switch_channel(channel);
    Ok(())
}

pub(crate) fn follow_channel_named(
    service: &Weak<HostService>,
    updater: &Arc<Updater>,
    channel: &str,
) -> Result<(), String> {
    let service = service.upgrade().ok_or("the host is stopping")?;
    let channel = channel.parse().map_err(|()| format!("unknown channel {channel:?}"))?;
    follow_channel(&service, updater, channel)
}

/// A ready version installs as soon as no client is watching, if the settings allow it.
fn start_auto_install(app: AppHandle, service: Arc<HostService>, updater: Arc<Updater>) {
    if cfg!(debug_assertions) {
        return;
    }
    let _ = std::thread::Builder::new().name("miroar-update-install".into()).spawn(move || {
        loop {
            std::thread::sleep(INSTALL_POLL);
            // A failure is logged by the updater, which then shows it in the settings.
            if updater.can_auto_install() && service.settings().auto_update && service.server().reserve() {
                let _ = install_update(&app, &service, &updater);
            }
        }
    });
}

/// The host must already be reserved (`Server::reserve`): no client arrives during the install.
pub fn install_update(app: &AppHandle, service: &HostService, updater: &Updater) -> Result<(), CommandError> {
    install_and_relaunch(app, updater).map_err(|error| {
        service.server().end_reservation();
        CommandError::new("updateFailed", error)
    })
}

fn install_and_relaunch(app: &AppHandle, updater: &Updater) -> Result<(), miroar_update::Error> {
    let target = updater.install()?;
    let is_visible = app.get_webview_window("main").and_then(|window| window.is_visible().ok());
    let args = if is_visible == Some(true) { vec![] } else { vec![HIDDEN_ARG.into()] };
    update::relaunch(app, target, args);
    Ok(())
}

/// The update asked by the watching client: its session keeps the host reserved until the restart.
struct LocalUpdates {
    app: AppHandle,
    /// Weak: the service owns the server, which owns this.
    service: Weak<HostService>,
    updater: Arc<Updater>,
}

impl HostUpdates for LocalUpdates {
    fn state(&self) -> HostUpdate {
        update::host_update(&self.updater.info())
    }

    fn check(&self) {
        self.updater.check_in_background();
    }

    fn install(&self) -> Result<(), String> {
        install_and_relaunch(&self.app, &self.updater).map_err(|error| error.to_string())
    }

    fn follow_channel(&self, channel: &str) -> Result<(), String> {
        follow_channel_named(&self.service, &self.updater, channel)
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
    start_mode: StartMode,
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

fn settings_of(host: &HostState) -> Result<HostSettings, CommandError> {
    Ok(HostSettings { start_mode: start_mode::current(), ..settings_from(host.config()?) })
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
        start_mode: StartMode::SignIn,
        computer_name: computer_name(),
    }
}

#[tauri::command]
pub fn host_network_interfaces() -> Vec<NetworkInterface> {
    network::interfaces()
}

/// The host's status, and what only the window knows: whether the agent holds the server, and answers.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WindowStatus<S: Serialize> {
    #[serde(flatten)]
    status: S,
    is_started_with_windows: bool,
    is_service_unreachable: bool,
}

fn unreachable_status() -> Value {
    let status = HostStatus {
        name: computer_name(),
        port: 0,
        local_address: None,
        is_interface_missing: false,
        public_networks: Vec::new(),
        is_listening: false,
        listen_error: None,
        session: None,
        paired_clients: Vec::new(),
        is_test_pattern: false,
    };
    window_status(status, true, true)
}

fn window_status(status: impl Serialize, is_started_with_windows: bool, is_service_unreachable: bool) -> Value {
    serde_json::to_value(WindowStatus { status, is_started_with_windows, is_service_unreachable }).unwrap_or_default()
}

#[tauri::command]
pub fn host_status(host: State<'_, HostState>) -> Value {
    match &host.control {
        Control::Local(service) => window_status(service.status(), false, false),
        Control::Agent(link) => match link.call(&Request::Status) {
            Ok(Reply::Value { value }) => window_status(value, true, false),
            _ => unreachable_status(),
        },
    }
}

#[tauri::command]
pub fn host_pin(host: State<'_, HostState>) -> Option<String> {
    if let Some(Ok(Reply::Pin { pin })) = host.agent().map(|link| link.call(&Request::Pin)) {
        return pin;
    }
    host.events.pin().clone()
}

#[tauri::command]
pub fn host_settings(host: State<'_, HostState>) -> Result<HostSettings, CommandError> {
    settings_of(&host)
}

/// What the settings page shows after "Default values", before it is saved. The start with Windows
/// stays: leaving it asks for administrator rights.
#[tauri::command]
pub fn host_default_settings() -> HostSettings {
    let start_mode = match start_mode::current() {
        StartMode::Boot => StartMode::Boot,
        StartMode::Off | StartMode::SignIn => StartMode::SignIn,
    };
    HostSettings { start_mode, ..settings_from(ServerConfig::default()) }
}

/// Moving to or from the start with Windows waits for the UAC prompt, then starts the app again.
#[tauri::command]
pub async fn save_host_settings(settings: HostSettings, app: AppHandle) -> Result<HostSettings, CommandError> {
    tauri::async_runtime::spawn_blocking(move || save_settings(&app, settings))
        .await
        .map_err(|error| CommandError::new("unknown", error))?
}

fn save_settings(app: &AppHandle, settings: HostSettings) -> Result<HostSettings, CommandError> {
    let host = app.state::<HostState>();
    let start_mode = settings.start_mode;
    host.apply(settings.into_config(host.config()?))?;
    if let Some(exe) = start_mode::change(start_mode::current(), start_mode)? {
        update::relaunch(app, exe, Vec::new());
    }
    settings_of(&host)
}

#[tauri::command]
pub fn host_retry_listening(host: State<'_, HostState>) -> Result<(), CommandError> {
    match &host.control {
        Control::Local(service) => {
            service.retry_listening();
            Ok(())
        }
        Control::Agent(link) => link.run(&Request::RetryListening),
    }
}

#[tauri::command]
pub fn host_forget_client(id: String, host: State<'_, HostState>) -> Result<(), CommandError> {
    match &host.control {
        Control::Local(service) => {
            service.forget_client(&id);
            Ok(())
        }
        Control::Agent(link) => link.run(&Request::ForgetClient { id }),
    }
}

#[tauri::command]
pub async fn host_check(app: AppHandle) -> Result<Value, CommandError> {
    tauri::async_runtime::spawn_blocking(move || check(&app.state::<HostState>()))
        .await
        .map_err(|error| CommandError::new("unknown", error))?
}

fn check(host: &HostState) -> Result<Value, CommandError> {
    match &host.control {
        Control::Local(service) => service
            .check()
            .map(|report| serde_json::to_value(report).unwrap_or_default())
            .ok_or_else(|| CommandError::new("hostBusy", "a client is watching")),
        Control::Agent(link) => match link.call(&Request::Check) {
            Ok(Reply::Value { value }) => Ok(value),
            Ok(Reply::Failed { kind, message }) => Err(CommandError::new(kind, message)),
            Ok(other) => Err(unexpected(&other)),
            Err(error) => Err(CommandError::new("serviceUnreachable", error)),
        },
    }
}

#[tauri::command]
pub fn set_tray_texts(texts: TrayTexts, host: State<'_, HostState>) {
    host.tray.set_texts(&texts);
}
