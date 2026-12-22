//! Watching a host, asked by the window or by a command (`local_api`), or a capture box plugged into
//! the client, asked by the window. The state lives here and the window follows it through events, so both stay in step. Connecting blocks (network, PIN entry,
//! opening the stream window): it never runs on the main thread, which runs the window loop the
//! stream window needs.
//!
//! The stream window opens as the connection starts and shows its progress, then its failure if
//! any. The main window hides meanwhile, and comes back once the stream window is gone if it was
//! shown when watching started.

use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::Duration;

use miroar_client_core::capture::{self, CaptureMode};
use miroar_client_core::capture_session::{CaptureRequest, CaptureSession, CaptureSound};
use miroar_client_core::hosts;
use miroar_client_core::network;
use miroar_client_core::platform::{
    ConnectStep, LoaderInfo, LoaderTexts, MenuTexts, OutputError, Platform, StreamView, VideoOutput, ViewAction,
    ViewHandler, WindowMode, WindowOptions,
};
use miroar_client_core::protocol::control::HostUpdate;
use miroar_client_core::protocol::video::{EncoderInfo, FormatLimit, Resolution, SourceColor, VideoFormat};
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
const EVENT_CAPTURE_OPENING: &str = "session-capture-opening";
const EVENT_CAPTURE_OPENED: &str = "session-capture-opened";
const EVENT_FAILED: &str = "session-failed";
const EVENT_HOST_UPDATE: &str = "session-host-update";
const EVENT_STREAM_SETTINGS: &str = "stream-settings-changed";

#[derive(Default)]
pub struct ActiveSession {
    current: Mutex<Option<Current>>,
    connecting: Mutex<Option<StreamSource>>,
    /// One connection at a time, whoever asks for it.
    turn: Mutex<()>,
    pin: Mutex<Option<Sender<Option<String>>>>,
    pin_request: Mutex<Option<PinRequest>>,
    next_id: AtomicU64,
    pub(crate) host_updates: host_update::HostUpdates,
    /// The stream window of a failed connection, until the user closes it or tries again.
    failed: Mutex<Option<Arc<dyn StreamView>>>,
    /// The main window was shown when watching started: it comes back once the stream window is gone.
    restores_main: AtomicBool,
    texts: Mutex<LoaderTexts>,
}

/// What is watched, or about to be.
#[derive(Debug, Clone, PartialEq, Eq)]
enum StreamSource {
    Host(SocketAddr),
    /// A saved capture box, by its id in the store.
    Capture(String),
}

impl StreamSource {
    fn host(&self) -> Option<SocketAddr> {
        match self {
            Self::Host(address) => Some(*address),
            Self::Capture(_) => None,
        }
    }

    fn capture(&self) -> Option<String> {
        match self {
            Self::Host(_) => None,
            Self::Capture(id) => Some(id.clone()),
        }
    }
}

struct Current {
    id: u64,
    /// The stream window's messages go through it while the stream plays.
    view: Arc<dyn StreamView>,
    watched: Watched,
}

enum Watched {
    Host {
        /// Shared with an ongoing host log read, which can delay its end by a few seconds.
        session: Arc<Session>,
        info: Box<ConnectedInfo>,
    },
    Capture {
        _session: CaptureSession,
        info: CaptureInfo,
    },
}

impl Current {
    fn host(&self) -> Option<(&Arc<Session>, &ConnectedInfo)> {
        match &self.watched {
            Watched::Host { session, info } => Some((session, info)),
            Watched::Capture { .. } => None,
        }
    }

    fn capture(&self) -> Option<&CaptureInfo> {
        match &self.watched {
            Watched::Host { .. } => None,
            Watched::Capture { info, .. } => Some(info),
        }
    }
}

/// The capture box being shown.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct CaptureInfo {
    id: String,
    name: String,
    mode: CaptureMode,
    sound: CaptureSound,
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
    opening_capture: Option<String>,
    capture: Option<CaptureInfo>,
    pin_request: Option<PinRequest>,
    /// `None` for a host that cannot update from the client.
    host_update: Option<HostUpdate>,
    reconnecting: Option<Reconnecting>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Failure {
    /// A capture box's name takes the place of the host's address.
    address: String,
    error: CommandError,
    /// The stream window shows it: the main window does not.
    is_shown_in_window: bool,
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

/// The stream window's texts, in the language of the main window.
#[tauri::command]
pub fn set_stream_texts(texts: LoaderTexts, active: State<'_, ActiveSession>) {
    *lock(&active.texts) = texts;
}

/// What the window shows when it opens: a command may have started a session before it.
#[tauri::command]
pub fn session_state(active: State<'_, ActiveSession>) -> SessionState {
    let current = lock(&active.current);
    let connecting = lock(&active.connecting).clone();
    let host = current.as_ref().and_then(Current::host);
    SessionState {
        connecting: connecting.as_ref().and_then(StreamSource::host),
        connected: host.map(|(_, info)| info.clone()),
        opening_capture: connecting.as_ref().and_then(StreamSource::capture),
        capture: current.as_ref().and_then(Current::capture).cloned(),
        pin_request: lock(&active.pin_request).clone(),
        host_update: host.and_then(|(session, _)| session.host_update()),
        reconnecting: active.host_updates.reconnecting(),
    }
}

/// Stops the current session, if any, then watches `address`, in a stream window opened at once.
/// Blocks: never on the main thread.
pub fn watch(app: &AppHandle, address: SocketAddr, options: &WatchOptions) -> Result<ConnectedInfo, CommandError> {
    watch_in_window(app, &StreamSource::Host(address), options, |view| try_watch_in(app, address, options, view))
}

/// The same for a saved capture box; `window`: for this time only, the saved choice stays.
pub fn watch_capture(app: &AppHandle, id: &str, window: Option<WindowMode>) -> Result<(), CommandError> {
    let options = WatchOptions { window, ..WatchOptions::default() };
    watch_in_window(app, &StreamSource::Capture(id.to_owned()), &options, |view| try_capture_in(app, id, view))
}

fn watch_in_window<T>(
    app: &AppHandle,
    source: &StreamSource,
    options: &WatchOptions,
    connect: impl FnOnce(&Arc<dyn StreamView>) -> Result<T, CommandError>,
) -> Result<T, CommandError> {
    host_update::cancel_reconnect(app);
    let active = app.state::<ActiveSession>();
    let is_watching = lock(&active.current).is_some() || lock(&active.connecting).is_some();
    let restores_main =
        crate::is_main_window_shown(app) || (is_watching && active.restores_main.load(Ordering::Acquire));
    active.restores_main.store(restores_main, Ordering::Release);
    let previous = lock(&active.failed).take();
    let view = match open_view(app, source, options) {
        Ok(view) => view,
        Err(error) => {
            drop(previous);
            emit_failure(app, source_label(app, source), error.clone());
            crate::quit_if_idle(app);
            return Err(error);
        }
    };
    if let Some(previous) = previous {
        previous.close();
    }
    let result = connect(&view);
    if let Err(error) = &result {
        show_failure(app, source, view, error);
    }
    result
}

fn source_label(app: &AppHandle, source: &StreamSource) -> String {
    match source {
        StreamSource::Host(address) => address.to_string(),
        StreamSource::Capture(_) => source_name(app, source),
    }
}

/// The name the user knows it by.
fn source_name(app: &AppHandle, source: &StreamSource) -> String {
    let store = app.state::<Store>();
    let store = store.lock();
    match source {
        StreamSource::Host(address) => store.host_name(*address).unwrap_or_else(|| address.to_string()),
        StreamSource::Capture(id) => store.capture_name(id).unwrap_or_else(|| id.clone()),
    }
}

/// `watch` without announcing a failure, the caller deciding whether to try again: the stream
/// window only opens once the stream starts.
pub fn try_watch(app: &AppHandle, address: SocketAddr, options: &WatchOptions) -> Result<ConnectedInfo, CommandError> {
    let view: Arc<dyn StreamView> =
        Arc::new(LateView { app: app.clone(), address, options: options.clone(), opened: OnceLock::new() });
    try_watch_in(app, address, options, &view)
}

fn try_watch_in(
    app: &AppHandle,
    address: SocketAddr,
    options: &WatchOptions,
    view: &Arc<dyn StreamView>,
) -> Result<ConnectedInfo, CommandError> {
    let active = app.state::<ActiveSession>();
    let _turn = lock(&active.turn);
    *lock(&active.connecting) = Some(StreamSource::Host(address));
    emit(app, EVENT_CONNECTING, address);
    stop(app);
    let result = connect_blocking(address, options, app, view);
    *lock(&active.connecting) = None;
    if let Ok(info) = &result {
        if view.is_shown() {
            crate::hide_main_window(app);
        }
        emit(app, EVENT_CONNECTED, info);
        crate::actions::stream_started(app, info.address, info.display.clone());
    }
    result
}

fn try_capture_in(app: &AppHandle, id: &str, view: &Arc<dyn StreamView>) -> Result<(), CommandError> {
    let active = app.state::<ActiveSession>();
    let _turn = lock(&active.turn);
    *lock(&active.connecting) = Some(StreamSource::Capture(id.to_owned()));
    emit(app, EVENT_CAPTURE_OPENING, id);
    stop(app);
    let result = open_capture(app, id, view);
    *lock(&active.connecting) = None;
    let info = result?;
    if view.is_shown() {
        crate::hide_main_window(app);
    }
    emit(app, EVENT_CAPTURE_OPENED, info);
    Ok(())
}

fn open_capture(app: &AppHandle, id: &str, view: &Arc<dyn StreamView>) -> Result<CaptureInfo, CommandError> {
    let missing = || CommandError::new("boxMissing", "the capture box is not plugged in");
    let plugged = capture::devices();
    let (device, name, mode, audio) = {
        let store = app.state::<Store>();
        let mut store = store.lock();
        let device = store.locate_capture(id, &plugged).ok_or_else(missing)?;
        let saved = store.captures(&plugged).into_iter().find(|capture| capture.id == id).ok_or_else(missing)?;
        (device.id, saved.name, saved.mode.ok_or_else(missing)?, store.settings().audio)
    };
    let active = app.state::<ActiveSession>();
    let session_id = active.next_id.fetch_add(1, Ordering::Relaxed);
    let has_ended = Arc::new(AtomicBool::new(false));
    let on_event = capture_events(app, session_id, has_ended.clone());
    let request = CaptureRequest { device, mode, audio };
    let (session, sound) = CaptureSession::start(&request, view.as_ref(), on_event).map_err(|error| {
        log::warn!("Capture box {name:?} not shown: {error}");
        CommandError::new(error.code(), error)
    })?;
    let info = CaptureInfo { id: id.to_owned(), name, mode, sound };
    let watched = Watched::Capture { _session: session, info: info.clone() };
    *lock(&active.current) = Some(Current { id: session_id, view: view.clone(), watched });
    if has_ended.load(Ordering::Acquire) {
        release(app.clone(), session_id, true);
    }
    Ok(info)
}

/// Relays the events of a capture box to the window; at its end, releases it (even if it ends
/// before it is kept: `has_ended`).
fn capture_events(app: &AppHandle, id: u64, has_ended: Arc<AtomicBool>) -> EventHandler {
    let app = app.clone();
    Arc::new(move |event: SessionEvent| {
        let is_over = matches!(event, SessionEvent::Ended { .. });
        emit(&app, EVENT_SESSION, event);
        if is_over {
            has_ended.store(true, Ordering::Release);
            release(app.clone(), id, true);
        }
    })
}

/// The stream window, showing the connection's progress until the stream plays. The main window
/// hides behind it.
fn open_view(
    app: &AppHandle,
    source: &StreamSource,
    options: &WatchOptions,
) -> Result<Arc<dyn StreamView>, CommandError> {
    let (window, expected, loader) = match source {
        StreamSource::Host(address) => host_window(app, *address, options),
        StreamSource::Capture(id) => capture_window(app, id, options),
    };
    let on_action = view_actions(app, source.clone(), options.clone());
    let platform = native_platform().map_err(|error| CommandError::new("output", error))?;
    let view =
        platform.open_view(&window, expected, loader, on_action).map_err(|error| CommandError::new("output", error))?;
    if view.is_shown() {
        crate::hide_main_window(app);
    }
    Ok(view)
}

/// The window's options, the picture's likely size and what the window says until it plays.
type StreamWindow = (WindowOptions, Option<Resolution>, LoaderInfo);

fn capture_window(app: &AppHandle, id: &str, options: &WatchOptions) -> StreamWindow {
    let store = app.state::<Store>();
    let store = store.lock();
    let saved = store.captures(&[]).into_iter().find(|capture| capture.id == id);
    let mode = saved.as_ref().and_then(|capture| capture.mode);
    let details = mode.map(|mode| format!("{} × {}", mode.resolution.width, mode.resolution.height));
    let loader = LoaderInfo {
        host_name: saved.map_or_else(|| id.to_owned(), |capture| capture.name),
        address: details.unwrap_or_default(),
        texts: lock(&app.state::<ActiveSession>().texts).clone().for_capture(),
        take_control: None,
    };
    (window_options(store.settings().window, options), mode.map(|mode| mode.resolution), loader)
}

fn host_window(app: &AppHandle, address: SocketAddr, options: &WatchOptions) -> StreamWindow {
    let (window, expected, host_name, take_control) = {
        let store = app.state::<Store>();
        let store = store.lock();
        let settings = store.settings();
        let host = store.hosts().into_iter().find(|host| host.address == address);
        let display = options.display.clone().or_else(|| host.as_ref().and_then(|host| host.display.clone()));
        let expected = host.as_ref().and_then(|host| {
            let displays = &host.displays;
            let shown = displays
                .iter()
                .find(|shown| Some(&shown.id) == display.as_ref())
                .or_else(|| displays.iter().find(|shown| shown.is_primary))?;
            Some(shown.resolution.fit_within(settings.format.resolution))
        });
        let host_name = host.map_or_else(|| address.to_string(), |host| host.name);
        (window_options(settings.window, options), expected, host_name, settings.actions.take_trigger())
    };
    let loader = LoaderInfo {
        host_name,
        address: address.to_string(),
        texts: lock(&app.state::<ActiveSession>().texts).clone(),
        take_control,
    };
    (window, expected, loader)
}

fn window_options(saved: WindowOptions, options: &WatchOptions) -> WindowOptions {
    WindowOptions { mode: options.window.unwrap_or(saved.mode), ..saved }
}

/// The failure stays in the stream window, if it has one, until the user closes it or tries again.
fn show_failure(app: &AppHandle, source: &StreamSource, view: Arc<dyn StreamView>, error: &CommandError) {
    let active = app.state::<ActiveSession>();
    let label = source_label(app, source);
    if view.is_closed() || error.kind() == "cancelled" {
        view.close();
        emit_failure(app, label, CommandError::new("cancelled", "cancelled from the stream window"));
        crate::quit_if_idle(app);
    } else if view.is_shown() {
        let name = source_name(app, source);
        let (title, detail) = lock(&active.texts).failure(&name, error.kind(), error.message());
        view.show_failure(&title, &detail);
        *lock(&active.failed) = Some(view);
        emit(app, EVENT_FAILED, Failure { address: label, error: error.clone(), is_shown_in_window: true });
    } else {
        emit_failure(app, label, error.clone());
        crate::quit_if_idle(app);
    }
}

/// What the user does in the stream window; called on the main thread. A reconnection opens the
/// window in the mode its menu last chose.
fn view_actions(app: &AppHandle, source: StreamSource, options: WatchOptions) -> ViewHandler {
    let app = app.clone();
    let options = Mutex::new(options);
    Arc::new(move |action| {
        if let ViewAction::Changed(window) = action {
            lock(&options).window = Some(window.mode);
        }
        let (app, source, options) = (app.clone(), source.clone(), lock(&options).clone());
        tauri::async_runtime::spawn_blocking(move || match action {
            ViewAction::Closed => stream_window_closed(&app),
            ViewAction::Retry | ViewAction::Reconnect => {
                let _ = match &source {
                    StreamSource::Host(address) => watch(&app, *address, &options).map(drop),
                    StreamSource::Capture(id) => watch_capture(&app, id, options.window),
                };
            }
            ViewAction::Changed(window) => keep_menu_choices(&app, &window),
            ViewAction::TakeControl { trigger, point } => crate::actions::take_control(&app, trigger, point),
        });
    })
}

/// The stream window's menu choices become the settings of the next streams.
fn keep_menu_choices(app: &AppHandle, window: &WindowOptions) {
    let settings = {
        let store = app.state::<Store>();
        let mut store = store.lock();
        let mut settings = store.settings();
        settings.window = settings.window.with_menu_choices(window);
        store.save_settings(settings.clone());
        settings
    };
    emit(app, EVENT_STREAM_SETTINGS, settings);
}

/// Before the stream plays, it cancels the connection; after, the session ends by itself.
fn stream_window_closed(app: &AppHandle) {
    let active = app.state::<ActiveSession>();
    let failed = lock(&active.failed).take();
    drop(failed);
    cancel_pin(app);
    leave_stream_window(app);
}

/// The main window comes back if it was shown when watching started; the app quits otherwise.
fn leave_stream_window(app: &AppHandle) {
    if app.state::<ActiveSession>().restores_main.load(Ordering::Acquire) {
        crate::show_main_window(app);
    } else {
        crate::quit_if_idle(app);
    }
}

/// Reconnecting after a host update: the stream window only opens once the stream starts, so that
/// each try does not open one.
struct LateView {
    app: AppHandle,
    address: SocketAddr,
    options: WatchOptions,
    opened: OnceLock<Arc<dyn StreamView>>,
}

impl StreamView for LateView {
    fn show_step(&self, _step: ConnectStep) {}

    fn show_failure(&self, _title: &str, _detail: &str) {}

    fn start_video(
        &self,
        format: &VideoFormat,
        color: Option<&SourceColor>,
    ) -> Result<Box<dyn VideoOutput>, OutputError> {
        let view = open_view(&self.app, &StreamSource::Host(self.address), &self.options)
            .map_err(|error| OutputError::Failed(error.message().to_owned()))?;
        view.show_step(ConnectStep::Video);
        let video = view.start_video(format, color);
        let _ = self.opened.set(view);
        video
    }

    fn is_closed(&self) -> bool {
        self.opened.get().is_some_and(|view| view.is_closed())
    }

    fn close(&self) {
        if let Some(view) = self.opened.get() {
            view.close();
        }
    }

    fn is_shown(&self) -> bool {
        self.opened.get().is_some_and(|view| view.is_shown())
    }

    fn show_notice(&self, text: &str) {
        if let Some(view) = self.opened.get() {
            view.show_notice(text);
        }
    }
}

/// Stopping waits for the session's threads to end, and the stream window closes on the
/// main thread: never from it.
pub fn stop(app: &AppHandle) {
    let current = lock(&app.state::<ActiveSession>().current).take();
    drop(current);
}

/// No session, none starting or awaited, no failure shown: the app has nothing left to show once
/// its window is closed.
pub fn is_idle(app: &AppHandle) -> bool {
    app.try_state::<ActiveSession>().is_none_or(|active| {
        lock(&active.current).is_none()
            && lock(&active.connecting).is_none()
            && lock(&active.failed).is_none()
            && !active.host_updates.is_busy()
    }) && !crate::actions::is_busy(app)
}

/// The window was closed while a PIN was asked: pairing is abandoned.
pub fn cancel_pin(app: &AppHandle) {
    if let Some(active) = app.try_state::<ActiveSession>()
        && let Some(sender) = lock(&active.pin).take()
    {
        let _ = sender.send(None);
    }
}

/// The stream window's menu texts, in the language of the main window.
pub fn menu_texts(app: &AppHandle) -> MenuTexts {
    lock(&app.state::<ActiveSession>().texts).menu.clone()
}

pub fn watched(app: &AppHandle) -> Option<ConnectedInfo> {
    lock(&app.state::<ActiveSession>().current).as_ref()?.host().map(|(_, info)| info.clone())
}

pub fn connecting(app: &AppHandle) -> Option<SocketAddr> {
    lock(&app.state::<ActiveSession>().connecting).as_ref().and_then(StreamSource::host)
}

/// The current session with a host, to read its logs.
pub fn current(app: &AppHandle) -> Option<Arc<Session>> {
    current_with_id(app).map(|(_, session)| session)
}

/// The window of the stream being watched.
pub fn stream_view(app: &AppHandle) -> Option<Arc<dyn StreamView>> {
    lock(&app.state::<ActiveSession>().current).as_ref().map(|current| current.view.clone())
}

/// The current session with a host and its id, which tells sessions apart.
pub fn current_with_id(app: &AppHandle) -> Option<(u64, Arc<Session>)> {
    let active = app.state::<ActiveSession>();
    let current = lock(&active.current);
    let current = current.as_ref()?;
    current.host().map(|(session, _)| (current.id, session.clone()))
}

pub fn emit_failure_of(app: &AppHandle, address: SocketAddr, error: CommandError) {
    emit_failure(app, address.to_string(), error);
}

/// A session ended by itself (stream window closed, host gone): it is released, unless another
/// one has replaced it meanwhile. `is_over`: no host update brings it back.
fn release(app: AppHandle, id: u64, is_over: bool) {
    tauri::async_runtime::spawn(async move {
        let ended = {
            let active = app.state::<ActiveSession>();
            let mut current = lock(&active.current);
            if current.as_ref().is_some_and(|current| current.id == id) { current.take() } else { None }
        };
        let was_current = ended.is_some();
        let handle = app.clone();
        let _ = tauri::async_runtime::spawn_blocking(move || drop(ended)).await;
        if was_current && is_over {
            leave_stream_window(&handle);
        } else {
            crate::quit_if_idle(&handle);
        }
    });
}

fn emit<T: Serialize + Clone>(app: &AppHandle, event: &str, payload: T) {
    if let Err(error) = app.emit(event, payload) {
        log::warn!("Event {event:?} not relayed: {error}");
    }
}

fn emit_failure(app: &AppHandle, address: String, error: CommandError) {
    emit(app, EVENT_FAILED, Failure { address, error, is_shown_in_window: false });
}

/// A paired host unreachable at its saved address but announced elsewhere on the local network is
/// tried there. An announcement proves nothing: the saved address only changes once the host has
/// authenticated with the pairing secret at the new one, and no pairing is started there.
fn connect_blocking(
    address: SocketAddr,
    options: &WatchOptions,
    app: &AppHandle,
    view: &Arc<dyn StreamView>,
) -> Result<ConnectedInfo, CommandError> {
    let announced = announced_elsewhere(app, address);
    if let Some(announced) = announced.filter(|announced| is_on_chosen_interface(app, *announced, address)) {
        log::info!("Trying {announced}, announced on the chosen network interface, before {address}");
        return connect_to(address, announced, options, app, view)
            .or_else(|_| connect_to(address, address, options, app, view));
    }
    let result = connect_to(address, address, options, app, view);
    match (&result, announced) {
        (Err(error), Some(announced)) if matches!(error.kind(), "unreachable" | "timedOut") && !view.is_closed() => {
            log::info!("Host unreachable at {address}, trying the address it announces: {announced}");
            connect_to(address, announced, options, app, view).or(result)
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
    view: &Arc<dyn StreamView>,
) -> Result<ConnectedInfo, CommandError> {
    let can_pair = saved == target;
    let store = app.state::<Store>();
    let (host_name, me, secret, settings, display) = {
        let store = store.lock();
        let host_name = store.host_name(saved).unwrap_or_else(|| saved.to_string());
        let display = options.display.clone().or_else(|| store.chosen_display(saved));
        (host_name, store.identity(&client_name()), store.secret(saved), store.settings(), display)
    };
    let config = SessionConfig {
        address: target,
        me,
        secret,
        format: settings.format,
        parity_percent: settings.parity_percent,
        audio: settings.audio,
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
    let result = Session::connect(config, view.as_ref(), platform.as_ref(), &mut ask_pin, on_event);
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
    let watched = Watched::Host { session: Arc::new(session), info: Box::new(info.clone()) };
    *lock(&active.current) = Some(Current { id, view: view.clone(), watched });
    if has_ended.load(Ordering::Acquire) {
        release(app.clone(), id, true);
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
            crate::actions::stream_ended(&app);
            release(app.clone(), id, *end != EndReason::HostUpdating);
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
