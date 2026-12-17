//! Watching a host from the app. Connecting blocks (network, PIN entry, opening the
//! stream window): it runs in Tauri's blocking pool, never on the main
//! thread, which runs the window loop the stream window needs.

use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::mpsc::{self, Sender};
use std::time::Duration;

use miroar_client_core::hosts;
use miroar_client_core::platform::Platform;
use miroar_client_core::protocol::video::{EncoderInfo, FormatLimit, VideoFormat};
use miroar_client_core::session::{EventHandler, Session, SessionConfig, SessionError, SessionEvent};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::commands::{CommandError, Store};
use crate::discovery::{self, LocalNetwork};

/// Without an answer within this delay, pairing is abandoned (the server forgets its code too).
const PIN_TIMEOUT: Duration = Duration::from_secs(120);

const EVENT_PIN_REQUESTED: &str = "session-pin-requested";
const EVENT_SESSION: &str = "session-event";

#[derive(Default)]
pub struct ActiveSession {
    /// Shared with an ongoing host log read, which can delay its end by a few seconds.
    session: Mutex<Option<Arc<Session>>>,
    pin: Mutex<Option<Sender<Option<String>>>>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectedInfo {
    address: SocketAddr,
    server_name: String,
    format: VideoFormat,
    has_audio: bool,
    display: Option<String>,
    encoder: Option<EncoderInfo>,
    limits: Vec<FormatLimit>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct PinRequest {
    address: SocketAddr,
    host_name: String,
}

#[tauri::command]
pub async fn connect(address: String, app: AppHandle) -> Result<ConnectedInfo, CommandError> {
    let address = hosts::parse_address(&address).map_err(|error| CommandError::new("invalidAddress", error))?;
    stop_active(&app).await;
    tauri::async_runtime::spawn_blocking(move || connect_blocking(address, &app))
        .await
        .map_err(|error| CommandError::new("unknown", error))?
}

#[tauri::command]
pub fn submit_pin(pin: Option<String>, active: State<'_, ActiveSession>) {
    if let Some(sender) = active.pin.lock().unwrap_or_else(|e| e.into_inner()).take() {
        let _ = sender.send(pin);
    }
}

#[tauri::command]
pub async fn disconnect(app: AppHandle) {
    stop_active(&app).await;
}

/// Stopping waits for the session's threads to end, and the stream window closes on the
/// main thread: never from it.
async fn stop_active(app: &AppHandle) {
    let session = app.state::<ActiveSession>().session.lock().unwrap_or_else(|e| e.into_inner()).take();
    if let Some(session) = session {
        let _ = tauri::async_runtime::spawn_blocking(move || drop(session)).await;
    }
}

/// The current session, to read its host's logs.
pub fn current(app: &AppHandle) -> Option<Arc<Session>> {
    app.state::<ActiveSession>().session.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// A paired host unreachable at its saved address but announced elsewhere on the local network is
/// tried there. An announcement proves nothing: the saved address only changes once the host has
/// authenticated with the pairing secret at the new one, and no pairing is started there.
fn connect_blocking(address: SocketAddr, app: &AppHandle) -> Result<ConnectedInfo, CommandError> {
    let result = connect_to(address, address, app);
    match (&result, announced_elsewhere(app, address)) {
        (Err(error), Some(announced)) if error.kind() == "unreachable" => {
            log::info!("Host unreachable at {address}, trying the address it announces: {announced}");
            connect_to(address, announced, app).or(result)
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

/// `saved`: the host's entry; `target`: where to reach it. Pairing only at the saved address.
fn connect_to(saved: SocketAddr, target: SocketAddr, app: &AppHandle) -> Result<ConnectedInfo, CommandError> {
    let can_pair = saved == target;
    let store = app.state::<Store>();
    let (host_name, me, secret, settings, display) = {
        let store = store.lock();
        let host_name = store.host_name(saved).unwrap_or_else(|| saved.to_string());
        let display = store.chosen_display(saved);
        (host_name, store.identity(&client_name()), store.secret(saved), store.settings(), display)
    };
    let config = SessionConfig {
        address: target,
        me,
        secret,
        format: settings.format,
        parity_percent: settings.parity_percent,
        audio: settings.audio,
        window: settings.window,
        display,
    };

    let active = app.state::<ActiveSession>();
    let (pin_sender, pin_receiver) = mpsc::channel();
    let mut ask_pin = || {
        if !can_pair {
            return None;
        }
        *active.pin.lock().unwrap_or_else(|e| e.into_inner()) = Some(pin_sender.clone());
        let request = PinRequest { address: saved, host_name: host_name.clone() };
        if let Err(error) = app.emit(EVENT_PIN_REQUESTED, request) {
            log::error!("Cannot show the PIN request: {error}");
            return None;
        }
        pin_receiver.recv_timeout(PIN_TIMEOUT).ok().flatten()
    };
    let events = app.clone();
    let on_event: EventHandler = Arc::new(move |event: SessionEvent| {
        if let Err(error) = events.emit(EVENT_SESSION, &event) {
            log::warn!("Session event lost: {error}");
        }
    });

    let platform = native_platform().map_err(|error| CommandError::new("output", error))?;
    let result = Session::connect(config, platform.as_ref(), &mut ask_pin, on_event);
    active.pin.lock().unwrap_or_else(|e| e.into_inner()).take();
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
    *active.session.lock().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(session));
    Ok(ConnectedInfo {
        address: target,
        server_name: connected.server.name,
        format: connected.format,
        has_audio: connected.audio.is_some(),
        display: connected.display,
        encoder: connected.encoder,
        limits: connected.limits,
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
