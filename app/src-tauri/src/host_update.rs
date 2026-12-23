//! The host's update, started from the client so that its user does not lose sight of the host:
//! the host installs while still watched and restarts; the client waits for it and watches it
//! again. With the client's update too, the client installs once the host is gone, and its new
//! version does the waiting (`cli::RESUME_ARG`).

use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use miroar_client_core::local_api::WatchRequest;
use miroar_client_core::protocol::control::{HostUpdate, HostUpdateState};
use miroar_update::{Channel, State as UpdateState, Version};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::cli;
use crate::commands::{CommandError, Store};
use crate::host::HIDDEN_ARG;
use crate::session::{self, ActiveSession, WatchOptions};
use crate::update::{self, AppUpdater};

const EVENT_RECONNECTING: &str = "session-reconnecting";
/// The host needs at least this long to install and start again.
const FIRST_TRY: Duration = Duration::from_secs(2);
const RETRY_EVERY: Duration = Duration::from_secs(2);
/// A host started with Windows restarts through its service, which waits a little more.
const GIVE_UP_AFTER: Duration = Duration::from_secs(180);
/// What waiting longer cannot fix.
const FINAL_ERRORS: [&str; 9] = [
    "versionMismatch",
    "hostTooOld",
    "clientTooOld",
    "notPaired",
    "authFailed",
    "wrongPin",
    "pairingLocked",
    "cancelled",
    "output",
];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Reconnecting {
    address: SocketAddr,
    host_name: String,
}

struct Waiting {
    id: u64,
    reconnecting: Reconnecting,
    /// The main window was hidden before: it hides again once the stream is back.
    is_window_hidden: bool,
}

#[derive(Default)]
pub struct HostUpdates {
    waiting: Mutex<Option<Waiting>>,
    next_id: AtomicU64,
    /// The session whose host restarts first, after which the client installs too.
    with_client: Mutex<Option<u64>>,
    /// The session whose host moves to the client's channel, whose version it then installs.
    following: Mutex<Option<(u64, Channel)>>,
    /// The client version the host was asked to look for, and in which session.
    asked_check: Mutex<Option<(u64, String)>>,
    /// The client installs and its new version starts: the app must not quit before.
    is_relaunching: AtomicBool,
}

impl HostUpdates {
    pub fn reconnecting(&self) -> Option<Reconnecting> {
        lock(&self.waiting).as_ref().map(|waiting| waiting.reconnecting.clone())
    }

    /// Waiting for the host, or about to start the new version.
    pub fn is_busy(&self) -> bool {
        self.is_relaunching.load(Ordering::Acquire) || lock(&self.waiting).is_some()
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

fn updates(app: &AppHandle) -> Option<&HostUpdates> {
    app.try_state::<ActiveSession>().map(|active| &active.inner().host_updates)
}

/// `with_client`: once the host is gone, the client installs its own ready version too.
/// `channel`: the host moves to it first, to find a version that its own channel does not give.
#[tauri::command]
pub async fn update_host(with_client: bool, channel: Option<Channel>, app: AppHandle) -> Result<(), CommandError> {
    tauri::async_runtime::spawn_blocking(move || start(&app, with_client, channel))
        .await
        .map_err(|error| CommandError::new("unknown", error))?
}

fn start(app: &AppHandle, with_client: bool, channel: Option<Channel>) -> Result<(), CommandError> {
    let (id, session) =
        session::current_with_id(app).ok_or_else(|| CommandError::new("notWatching", "no host is watched"))?;
    let updates = updates(app).ok_or_else(|| CommandError::new("notWatching", "not a client"))?;
    let with_client = with_client && is_client_ready(app);
    *lock(&updates.with_client) = with_client.then_some(id);
    *lock(&updates.following) = channel.map(|channel| (id, channel));
    if let Some(channel) = channel {
        log::info!("Asking the host to move to the {channel:?} channel, then to install its version");
        return session
            .set_host_channel(channel.name())
            .map_err(|error| CommandError::new("hostUpdateUnavailable", error));
    }
    log::info!("Asking the host to install its update{}", if with_client { ", then the client" } else { "" });
    session.install_host_update().map_err(|error| CommandError::new("hostUpdateUnavailable", error))
}

fn is_client_ready(app: &AppHandle) -> bool {
    app.try_state::<AppUpdater>().is_some_and(|updater| matches!(updater.updater().state(), UpdateState::Ready { .. }))
}

pub fn host_update_changed(app: &AppHandle, session_id: u64, update: &HostUpdate) {
    if let HostUpdateState::Failed { kind } = &update.state {
        log::warn!("The host could not update: {kind}");
        forget_client_install(app, session_id);
    }
    install_once_followed(app, session_id, update);
    ask_host_to_check(app);
}

fn forget_client_install(app: &AppHandle, session_id: u64) {
    if let Some(updates) = updates(app) {
        lock(&updates.with_client).take_if(|id| *id == session_id);
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Follow {
    Wait,
    Install,
    /// Nothing to install on this channel, or not without the host's user.
    GiveUp,
}

fn follow_step(channel: Channel, update: &HostUpdate) -> Follow {
    if update.channel.as_deref() != Some(channel.name()) {
        return Follow::Wait;
    }
    match update.state {
        HostUpdateState::Ready { .. } => Follow::Install,
        HostUpdateState::UpToDate | HostUpdateState::Available { .. } | HostUpdateState::Failed { .. } => {
            Follow::GiveUp
        }
        _ => Follow::Wait,
    }
}

/// The host moved to the client's channel because its user clicked: its version installs without another click.
fn install_once_followed(app: &AppHandle, session_id: u64, update: &HostUpdate) {
    let Some(updates) = updates(app) else {
        return;
    };
    let step = {
        let mut following = lock(&updates.following);
        let step = match *following {
            Some((id, channel)) if id == session_id => follow_step(channel, update),
            _ => return,
        };
        if step != Follow::Wait {
            *following = None;
        }
        step
    };
    match step {
        Follow::Wait => {}
        Follow::GiveUp => forget_client_install(app, session_id),
        Follow::Install => {
            if let Some((_, session)) = session::current_with_id(app).filter(|(id, _)| *id == session_id)
                && let Err(error) = session.install_host_update()
            {
                log::warn!("Cannot ask the host to install its update: {error}");
            }
        }
    }
}

/// The client found a version the watched host does not know of yet: the host looks for it too,
/// once per version and session.
pub fn ask_host_to_check(app: &AppHandle) {
    let Some(updates) = updates(app) else {
        return;
    };
    let Some(version) = app.try_state::<AppUpdater>().and_then(|updater| new_version(&updater.updater().state()))
    else {
        return;
    };
    let Some((id, session)) = session::current_with_id(app) else {
        return;
    };
    let Some(host) = session.host_update() else {
        return;
    };
    let is_known = host.current == version || host.state.version() == Some(version.as_str());
    let is_busy = matches!(host.state, HostUpdateState::Checking | HostUpdateState::Installing { .. });
    if is_known || is_busy || !can_find(&host, &version) {
        return;
    }
    let asked = (id, version);
    if lock(&updates.asked_check).replace(asked.clone()) == Some(asked.clone()) {
        return;
    }
    log::info!("Version {:?} is out: asking the host to look for it", asked.1);
    if let Err(error) = session.check_host_update() {
        log::warn!("Cannot ask the host to look for its update: {error}");
    }
}

/// A host on a more stable channel never finds the client's beta.
fn can_find(host: &HostUpdate, version: &str) -> bool {
    let channel = host.channel.as_deref().and_then(|name| name.parse::<Channel>().ok());
    match (channel, Version::parse(version)) {
        (Some(channel), Some(version)) => channel.accepts(version),
        _ => true,
    }
}

/// The "Check" button: the watched host looks too.
pub fn check_with_host(app: &AppHandle) {
    if updates(app).is_none() {
        return;
    }
    if let Some(session) = session::current(app).filter(|session| session.host_update().is_some())
        && let Err(error) = session.check_host_update()
    {
        log::warn!("Cannot ask the host to look for its update: {error}");
    }
}

fn new_version(state: &UpdateState) -> Option<String> {
    match state {
        UpdateState::Available { version, .. }
        | UpdateState::Downloading { version, .. }
        | UpdateState::Ready { version, .. } => Some(version.clone()),
        _ => None,
    }
}

/// The session ended because the host restarts to install the update this client asked for.
pub fn host_restarting(app: &AppHandle, session_id: u64, address: SocketAddr, options: WatchOptions) {
    let Some(updates) = updates(app) else {
        return;
    };
    log::info!("The host restarts to install its update");
    let is_window_hidden = !crate::is_main_window_shown(app);
    if lock(&updates.with_client).take() == Some(session_id) {
        updates.is_relaunching.store(true, Ordering::Release);
        match install_and_resume(app, address, &options, is_window_hidden) {
            Ok(()) => return,
            Err(error) => {
                updates.is_relaunching.store(false, Ordering::Release);
                log::error!("Cannot install the client update: {error}; waiting for the host instead");
            }
        }
    }
    wait_for_host(app, address, options, is_window_hidden);
}

fn install_and_resume(
    app: &AppHandle,
    address: SocketAddr,
    options: &WatchOptions,
    is_window_hidden: bool,
) -> Result<(), miroar_update::Error> {
    let target = app.state::<AppUpdater>().updater().install()?;
    let mut args = cli::resume_args(address, options.display.as_deref(), options.window);
    if is_window_hidden {
        args.push(HIDDEN_ARG.into());
    }
    log::info!("Client update installed: the new version watches the host again once it is back");
    update::relaunch(app, target, args);
    Ok(())
}

/// At the start of the version installed with the host's: waits for the host as the old one would have.
pub fn resume(app: &AppHandle, request: &WatchRequest, is_window_hidden: bool) {
    let Ok(address) = request.host.parse::<SocketAddr>() else {
        return log::warn!("Cannot watch {:?} again: not an address", request.host);
    };
    log::info!("Updated with the host: watching {address} again once it is back");
    let options = WatchOptions { display: request.display.clone(), window: request.window };
    wait_for_host(app, address, options, is_window_hidden);
}

/// The main window shows the wait, the stream window being closed.
fn wait_for_host(app: &AppHandle, address: SocketAddr, options: WatchOptions, is_window_hidden: bool) {
    let Some(updates) = updates(app) else {
        return;
    };
    let id = updates.next_id.fetch_add(1, Ordering::Relaxed);
    let host_name = app.state::<Store>().lock().host_name(address).unwrap_or_else(|| address.to_string());
    let reconnecting = Reconnecting { address, host_name };
    *lock(&updates.waiting) = Some(Waiting { id, reconnecting: reconnecting.clone(), is_window_hidden });
    emit_reconnecting(app, Some(reconnecting));
    crate::show_main_window(app);
    let handle = app.clone();
    let spawned =
        thread::Builder::new().name("miroar-reconnect".into()).spawn(move || reconnect(&handle, id, address, &options));
    if let Err(error) = spawned {
        finish(app, id, address, Err(CommandError::new("unknown", error)));
    }
}

fn reconnect(app: &AppHandle, id: u64, address: SocketAddr, options: &WatchOptions) {
    let deadline = Instant::now() + GIVE_UP_AFTER;
    thread::sleep(FIRST_TRY);
    while is_waiting(app, id) {
        match session::try_watch(app, address, options) {
            Ok(_) => return finish(app, id, address, Ok(())),
            Err(error) if FINAL_ERRORS.contains(&error.kind()) || Instant::now() >= deadline => {
                return finish(app, id, address, Err(error));
            }
            Err(error) => log::info!("Host not back yet: {}", error.message()),
        }
        thread::sleep(RETRY_EVERY);
    }
}

fn is_waiting(app: &AppHandle, id: u64) -> bool {
    updates(app).is_some_and(|updates| lock(&updates.waiting).as_ref().is_some_and(|waiting| waiting.id == id))
}

fn finish(app: &AppHandle, id: u64, address: SocketAddr, result: Result<(), CommandError>) {
    let Some(updates) = updates(app) else {
        return;
    };
    let waiting = {
        let mut waiting = lock(&updates.waiting);
        if waiting.as_ref().is_some_and(|waiting| waiting.id == id) { waiting.take() } else { None }
    };
    let Some(waiting) = waiting else {
        return;
    };
    emit_reconnecting(app, None);
    match result {
        Ok(()) => {
            log::info!("Host back after its update");
            if waiting.is_window_hidden
                && let Some(window) = app.get_webview_window("main")
            {
                let _ = window.hide();
            }
        }
        Err(error) => {
            log::warn!("Gave up waiting for the host after its update: {}", error.message());
            session::emit_failure_of(app, address, error);
            crate::quit_if_idle(app);
        }
    }
}

/// The user stops watching, or watches something else.
pub fn cancel_reconnect(app: &AppHandle) {
    if let Some(updates) = updates(app)
        && lock(&updates.waiting).take().is_some()
    {
        log::info!("No longer waiting for the host");
        emit_reconnecting(app, None);
    }
}

fn emit_reconnecting(app: &AppHandle, reconnecting: Option<Reconnecting>) {
    if let Err(error) = app.emit(EVENT_RECONNECTING, reconnecting) {
        log::warn!("Event {EVENT_RECONNECTING:?} not relayed: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn host(channel: &str, state: HostUpdateState) -> HostUpdate {
        HostUpdate { current: "0.11.0".into(), state, channel: Some(channel.into()) }
    }

    #[test]
    fn the_host_installs_once_it_has_the_version_of_the_client_channel() {
        let ready = || HostUpdateState::Ready { version: "0.12.0-beta.1".into() };
        let downloading = HostUpdateState::Downloading { version: "0.12.0-beta.1".into(), percent: 10 };
        assert_eq!(follow_step(Channel::Beta, &host("stable", ready())), Follow::Wait);
        assert_eq!(follow_step(Channel::Beta, &host("stable", HostUpdateState::UpToDate)), Follow::Wait);
        assert_eq!(follow_step(Channel::Beta, &host("beta", HostUpdateState::Checking)), Follow::Wait);
        assert_eq!(follow_step(Channel::Beta, &host("beta", downloading)), Follow::Wait);
        assert_eq!(follow_step(Channel::Beta, &host("beta", ready())), Follow::Install);
        assert_eq!(follow_step(Channel::Beta, &host("beta", HostUpdateState::UpToDate)), Follow::GiveUp);
    }

    #[test]
    fn a_host_is_not_asked_for_what_its_channel_hides() {
        assert!(!can_find(&host("stable", HostUpdateState::UpToDate), "0.12.0-beta.1"));
        assert!(can_find(&host("beta", HostUpdateState::UpToDate), "0.12.0"));
        let old = HostUpdate { channel: None, ..host("", HostUpdateState::UpToDate) };
        assert!(can_find(&old, "0.12.0-beta.1"));
    }
}
