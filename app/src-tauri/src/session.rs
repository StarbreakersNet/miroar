//! Regarder un hôte depuis l'app. La connexion bloque (réseau, saisie du PIN, ouverture de la
//! fenêtre du flux) : elle tourne dans le pool bloquant de Tauri, jamais sur le thread
//! principal, qui fait tourner la boucle des fenêtres dont la fenêtre du flux a besoin.

use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::mpsc::{self, Sender};
use std::time::Duration;

use miroar_client_core::hosts;
use miroar_client_core::platform::Platform;
use miroar_client_core::protocol::video::VideoFormat;
use miroar_client_core::session::{EventHandler, Session, SessionConfig, SessionError, SessionEvent};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::commands::{CommandError, Store};

/// Sans réponse dans ce délai, l'appairage est abandonné (le serveur oublie aussi son code).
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

/// Arrêter attend la fin des threads de la session, et la fenêtre du flux se ferme sur le
/// thread principal : jamais depuis lui.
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

fn connect_blocking(address: SocketAddr, app: &AppHandle) -> Result<ConnectedInfo, CommandError> {
    let store = app.state::<Store>();
    let (host_name, me, secret, settings) = {
        let store = store.lock();
        let host_name = store.host_name(address).unwrap_or_else(|| address.to_string());
        (host_name, store.identity(&client_name()), store.secret(address), store.settings())
    };
    let config = SessionConfig {
        address,
        me,
        secret,
        format: settings.format,
        parity_percent: settings.parity_percent,
        audio: settings.audio,
        window: settings.window,
    };

    let active = app.state::<ActiveSession>();
    let (pin_sender, pin_receiver) = mpsc::channel();
    let mut ask_pin = || {
        *active.pin.lock().unwrap_or_else(|e| e.into_inner()) = Some(pin_sender.clone());
        let request = PinRequest { address, host_name: host_name.clone() };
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
        if matches!(error.code().as_str(), "notPaired" | "authFailed") {
            store.lock().forget_pairing(address);
        }
        log::warn!("Connection to {address} failed: {error}");
        command_error(&error)
    })?;

    if secret != Some(connected.secret) {
        store.lock().save_pairing(address, &connected.server.id, &connected.secret);
    }
    *active.session.lock().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(session));
    Ok(ConnectedInfo {
        address,
        server_name: connected.server.name,
        format: connected.format,
        has_audio: connected.audio.is_some(),
    })
}

fn command_error(error: &SessionError) -> CommandError {
    CommandError::new(error.code(), error)
}

#[cfg(target_os = "macos")]
fn native_platform() -> Result<Box<dyn Platform>, miroar_client_core::platform::OutputError> {
    Ok(Box::new(miroar_client_core::macos::MacPlatform::new()?))
}

/// Sans affichage natif (Linux, Windows) : le flux est reçu et compté, les stats arrivent quand même.
#[cfg(not(target_os = "macos"))]
fn native_platform() -> Result<Box<dyn Platform>, miroar_client_core::platform::OutputError> {
    Ok(Box::new(miroar_client_core::platform::NullPlatform::default()))
}

/// Nom de ce client, montré par le serveur pendant l'appairage.
fn client_name() -> String {
    std::env::var("HOSTNAME").ok().filter(|name| !name.is_empty()).unwrap_or_else(|| "Client".to_owned())
}
