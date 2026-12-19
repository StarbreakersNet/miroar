//! Watching a host, asked by the window or by a command (`local_api`). The state lives here and the
//! window follows it through events, so both stay in step. Connecting blocks (network, PIN entry,
//! opening the stream window): it never runs on the main thread, which runs the window loop the
//! stream window needs.

use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use miroar_client_core::hosts;
use miroar_client_core::network;
use miroar_client_core::platform::{Platform, WindowMode};
use miroar_client_core::protocol::control::HostUpdate;
use miroar_client_core::protocol::video::{EncoderInfo, FormatLimit, VideoFormat};
use miroar_client_core::session::{EndReason, EventHandler, Session, SessionConfig, SessionError, SessionEvent};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::commands::{CommandError, Store};
use crate::discovery::{self, LocalNetwork};
use crate::host_update::{self, Reconnecting};

/// Without an answer within this delay, pairing is abandoned (the server forgets its code too).
const PIN_TIMEOUT: Duration = Duration::from_secs(120);

const EVENT_PIN_REQUESTED: &str = "session-pin-requested";
const EVENT_SESSION: &str = "session-event";
const EVENT_CONNECTING: &str = "session-connecting";
const EVENT_CONNECTED: &str = "session-connected";
const EVENT_FAILED: &str = "session-failed";
const EVENT_HOST_UPDATE: &str = "session-host-update";

#[derive(Default)]
pub struct ActiveSession {
    current: Mutex<Option<Current>>,
    connecting: Mutex<Option<SocketAddr>>,
    /// One connection at a time, whoever asks for it.
    turn: Mutex<()>,
    pin: Mutex<Option<Sender<Option<String>>>>,
    pin_request: Mutex<Option<PinRequest>>,
    next_id: AtomicU64,
    pub(crate) host_updates: host_update::HostUpdates,
}

struct Current {
    id: u64,
    /// Shared with an ongoing host log read, which can delay its end by a few seconds.
    session: Arc<Session>,
    info: ConnectedInfo,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectedInfo {
    pub address: SocketAddr,
    pub server_name: String,
    format: VideoFormat,
    has_audio: bool,
    pub display: Option<String>,
    encoder: Option<EncoderInfo>,
    limits: Vec<FormatLimit>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct PinRequest {
    address: SocketAddr,
    host_name: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionState {
    connecting: Option<SocketAddr>,
    connected: Option<ConnectedInfo>,
    pin_request: Option<PinRequest>,
    /// `None` for a host that cannot update from the client.
    host_update: Option<HostUpdate>,
    reconnecting: Option<Reconnecting>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Failure {
    address: String,
    error: CommandError,
}

/// Choices for one session only, the saved ones stay.
#[derive(Debug, Clone, Default)]
pub struct WatchOptions {
    /// A host display id.
    pub display: Option<String>,
    pub window: Option<WindowMode>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// Errors reach the window as an event, like those of a command.
#[tauri::command]
pub async fn connect(address: String, app: AppHandle) {
    let _ = tauri::async_runtime::spawn_blocking(move || match hosts::parse_address(&address) {
        Ok(address) => {
            let _ = watch(&app, address, &WatchOptions::default());
        }
        Err(error) => emit_failure(&app, address, CommandError::new("invalidAddress", error)),
    })
    .await;
}

#[tauri::command]
pub fn submit_pin(pin: Option<String>, active: State<'_, ActiveSession>) {
    if let Some(sender) = lock(&active.pin).take() {
        let _ = sender.send(pin);
    }
}

/// Also gives up waiting for a host that restarts after its update.
#[tauri::command]
pub async fn disconnect(app: AppHandle) {
    let _ = tauri::async_runtime::spawn_blocking(move || {
        host_update::cancel_reconnect(&app);
        stop(&app);
    })
    .await;
}

/// What the window shows when it opens: a command may have started a session before it.
#[tauri::command]
pub fn session_state(active: State<'_, ActiveSession>) -> SessionState {
    let current = lock(&active.current);
    SessionState {
        connecting: *lock(&active.connecting),
        connected: current.as_ref().map(|current| current.info.clone()),
        pin_request: lock(&active.pin_request).clone(),
        host_update: current.as_ref().and_then(|current| current.session.host_update()),
        reconnecting: active.host_updates.reconnecting(),
    }
}

/// Stops the current session, if any, then watches `address`. Blocks: never on the main thread.
pub fn watch(app: &AppHandle, address: SocketAddr, options: &WatchOptions) -> Result<ConnectedInfo, CommandError> {
    host_update::cancel_reconnect(app);
    let result = try_watch(app, address, options);
    if let Err(error) = &result {
        emit_failure(app, address.to_string(), error.clone());
        crate::quit_if_idle(app);
    }
    result
}

/// `watch` without announcing a failure: the caller decides whether to try again.
pub fn try_watch(app: &AppHandle, address: SocketAddr, options: &WatchOptions) -> Result<ConnectedInfo, CommandError> {
    let active = app.state::<ActiveSession>();
    let _turn = lock(&active.turn);
    *lock(&active.connecting) = Some(address);
    emit(app, EVENT_CONNECTING, address);
    stop(app);
    let result = connect_blocking(address, options, app);
    *lock(&active.connecting) = None;
    if let Ok(info) = &result {
        emit(app, EVENT_CONNECTED, info);
    }
    result
}

/// Stopping waits for the session's threads to end, and the stream window closes on the
/// main thread: never from it.
pub fn stop(app: &AppHandle) {
    let current = lock(&app.state::<ActiveSession>().current).take();
    drop(current);
}

/// No session, none starting or awaited: the app has nothing left to show once its window is closed.
pub fn is_idle(app: &AppHandle) -> bool {
    app.try_state::<ActiveSession>().is_none_or(|active| {
        lock(&active.current).is_none() && lock(&active.connecting).is_none() && !active.host_updates.is_busy()
    })
}

/// The window was closed while a PIN was asked: pairing is abandoned.
pub fn cancel_pin(app: &AppHandle) {
    if let Some(active) = app.try_state::<ActiveSession>()
        && let Some(sender) = lock(&active.pin).take()
    {
        let _ = sender.send(None);
    }
}

pub fn watched(app: &AppHandle) -> Option<ConnectedInfo> {
    lock(&app.state::<ActiveSession>().current).as_ref().map(|current| current.info.clone())
}

pub fn connecting(app: &AppHandle) -> Option<SocketAddr> {
    *lock(&app.state::<ActiveSession>().connecting)
}

/// The current session, to read its host's logs.
pub fn current(app: &AppHandle) -> Option<Arc<Session>> {
    lock(&app.state::<ActiveSession>().current).as_ref().map(|current| current.session.clone())
}

/// The current session with its id, which tells sessions apart.
pub fn current_with_id(app: &AppHandle) -> Option<(u64, Arc<Session>)> {
    lock(&app.state::<ActiveSession>().current).as_ref().map(|current| (current.id, current.session.clone()))
}

pub fn emit_failure_of(app: &AppHandle, address: SocketAddr, error: CommandError) {
    emit_failure(app, address.to_string(), error);
}

/// A session ended by itself (stream window closed, host gone): it is released, unless another
/// one has replaced it meanwhile.
fn release(app: AppHandle, id: u64) {
    tauri::async_runtime::spawn(async move {
        let ended = {
            let active = app.state::<ActiveSession>();
            let mut current = lock(&active.current);
            if current.as_ref().is_some_and(|current| current.id == id) { current.take() } else { None }
        };
        let handle = app.clone();
        let _ = tauri::async_runtime::spawn_blocking(move || drop(ended)).await;
        crate::quit_if_idle(&handle);
    });
}

fn emit<T: Serialize + Clone>(app: &AppHandle, event: &str, payload: T) {
    if let Err(error) = app.emit(event, payload) {
        log::warn!("Event {event:?} not relayed: {error}");
    }
}

fn emit_failure(app: &AppHandle, address: String, error: CommandError) {
    emit(app, EVENT_FAILED, Failure { address, error });
}

/// A paired host unreachable at its saved address but announced elsewhere on the local network is
/// tried there. An announcement proves nothing: the saved address only changes once the host has
/// authenticated with the pairing secret at the new one, and no pairing is started there.
fn connect_blocking(
    address: SocketAddr,
    options: &WatchOptions,
    app: &AppHandle,
) -> Result<ConnectedInfo, CommandError> {
    let announced = announced_elsewhere(app, address);
    if let Some(announced) = announced.filter(|announced| is_on_chosen_interface(app, *announced, address)) {
        log::info!("Trying {announced}, announced on the chosen network interface, before {address}");
        return connect_to(address, announced, options, app).or_else(|_| connect_to(address, address, options, app));
    }
    let result = connect_to(address, address, options, app);
    match (&result, announced) {
        (Err(error), Some(announced)) if matches!(error.kind(), "unreachable" | "timedOut") => {
            log::info!("Host unreachable at {address}, trying the address it announces: {announced}");
            connect_to(address, announced, options, app).or(result)
        }
        _ => result,
    }
}

fn announced_elsewhere(app: &AppHandle, saved: SocketAddr) -> Option<SocketAddr> {
    let server_id = {
        let store = app.state::<Store>();
        let store = store.lock();
        store.secret(saved)?;
        store.server_id(saved)?
    };
    app.state::<LocalNetwork>()
        .hosts()
        .into_iter()
        .find(|host| host.server_id == server_id && host.address != saved)
        .map(|host| host.address)
}

/// Whether `announced` is on the network interface chosen in the settings, and `saved` is not.
fn is_on_chosen_interface(app: &AppHandle, announced: SocketAddr, saved: SocketAddr) -> bool {
    let Some(interface) = app.state::<Store>().lock().settings().network_interface else {
        return false;
    };
    let networks = network::ipv4_networks(Some(&interface));
    network::is_on_network(announced.ip(), &networks) && !network::is_on_network(saved.ip(), &networks)
}

/// `saved`: the host's entry; `target`: where to reach it. Pairing only at the saved address.
fn connect_to(
    saved: SocketAddr,
    target: SocketAddr,
    options: &WatchOptions,
    app: &AppHandle,
) -> Result<ConnectedInfo, CommandError> {
    let can_pair = saved == target;
    let store = app.state::<Store>();
    let (host_name, me, secret, settings, display) = {
        let store = store.lock();
        let host_name = store.host_name(saved).unwrap_or_else(|| saved.to_string());
        let display = options.display.clone().or_else(|| store.chosen_display(saved));
        (host_name, store.identity(&client_name()), store.secret(saved), store.settings(), display)
    };
    let mut window = settings.window;
    window.mode = options.window.unwrap_or(window.mode);
    let config = SessionConfig {
        address: target,
        me,
        secret,
        format: settings.format,
        parity_percent: settings.parity_percent,
        audio: settings.audio,
        window,
        display,
        interface: settings.network_interface,
    };

    let active = app.state::<ActiveSession>();
    let (pin_sender, pin_receiver) = mpsc::channel();
    let mut ask_pin = || {
        if !can_pair {
            return None;
        }
        *lock(&active.pin) = Some(pin_sender.clone());
        let request = PinRequest { address: saved, host_name: host_name.clone() };
        *lock(&active.pin_request) = Some(request.clone());
        crate::show_main_window(app);
        if let Err(error) = app.emit(EVENT_PIN_REQUESTED, request) {
            log::error!("Cannot show the PIN request: {error}");
            return None;
        }
        pin_receiver.recv_timeout(PIN_TIMEOUT).ok().flatten()
    };
    let id = active.next_id.fetch_add(1, Ordering::Relaxed);
    let has_ended = Arc::new(AtomicBool::new(false));
    let on_event = session_events(app, id, has_ended.clone(), (target, options.clone()));

    let platform = native_platform().map_err(|error| CommandError::new("output", error))?;
    let result = Session::connect(config, platform.as_ref(), &mut ask_pin, on_event);
    lock(&active.pin).take();
    lock(&active.pin_request).take();
    let (session, connected) = result.map_err(|error| {
        if can_pair && matches!(error.code().as_str(), "notPaired" | "authFailed") {
            store.lock().forget_pairing(saved);
        }
        log::warn!("Connection to {target} failed: {error}");
        command_error(&error)
    })?;

    {
        let mut store = store.lock();
        if target != saved && store.move_host(saved, target) {
            discovery::relay_hosts(app, store.hosts());
        }
        if secret != Some(connected.secret) {
            store.save_pairing(target, &connected.server.id, &connected.secret);
        }
        store.save_displays(target, connected.displays, connected.display.clone());
    }
    let info = ConnectedInfo {
        address: target,
        server_name: connected.server.name,
        format: connected.format,
        has_audio: connected.audio.is_some(),
        display: connected.display,
        encoder: connected.encoder,
        limits: connected.limits,
    };
    *lock(&active.current) = Some(Current { id, session: Arc::new(session), info: info.clone() });
    if has_ended.load(Ordering::Acquire) {
        release(app.clone(), id);
    }
    host_update::ask_host_to_check(app);
    Ok(info)
}

/// Relays the session's events to the window; at its end, releases it (even if it ends before it
/// is kept: `has_ended`). `watched`: where and how, to come back after a host update.
fn session_events(
    app: &AppHandle,
    id: u64,
    has_ended: Arc<AtomicBool>,
    watched: (SocketAddr, WatchOptions),
) -> EventHandler {
    let app = app.clone();
    Arc::new(move |event: SessionEvent| {
        if let SessionEvent::HostUpdate { update } = &event {
            emit(&app, EVENT_HOST_UPDATE, update);
            host_update::host_update_changed(&app, id, update);
            return;
        }
        if let Err(error) = app.emit(EVENT_SESSION, &event) {
            log::warn!("Session event lost: {error}");
        }
        if let SessionEvent::Ended { end } = &event {
            if *end == EndReason::HostUpdating {
                let (address, options) = watched.clone();
                host_update::host_restarting(&app, id, address, options);
            }
            has_ended.store(true, Ordering::Release);
            release(app.clone(), id);
        }
    })
}

fn command_error(error: &SessionError) -> CommandError {
    CommandError::new(error.code(), error)
}

#[cfg(target_os = "macos")]
fn native_platform() -> Result<Box<dyn Platform>, miroar_client_core::platform::OutputError> {
    Ok(Box::new(miroar_client_core::macos::MacPlatform::new()?))
}

/// Without native display (Linux, Windows): the stream is received and counted, stats still arrive.
#[cfg(not(target_os = "macos"))]
fn native_platform() -> Result<Box<dyn Platform>, miroar_client_core::platform::OutputError> {
    Ok(Box::new(miroar_client_core::platform::NullPlatform::default()))
}

/// Shown by the host among its paired clients: the device name of the system settings.
fn client_name() -> String {
    whoami::devicename()
        .ok()
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "Client".to_owned())
}
