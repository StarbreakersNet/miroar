//! The host started with Windows (`miroar.exe --agent`, run by the service in the session shown on
//! the screen, as the system): the same host as the window's, without a window. Its files are the
//! computer's (`HostPaths::machine`); it updates itself, then exits so that the service starts the
//! new version. The window drives it through `agent_api`.

use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::thread;
use std::time::Duration;

use miroar_client_core::protocol::control::{HostStats, HostUpdate};
use miroar_logging::Side;
use miroar_server::config::{HostPaths, ServerConfig};
use miroar_server::control::{HostEvents, HostUpdates};
use miroar_server::service::HostService;
use miroar_server::store::ServerStore;
use miroar_update::{Program, Updater};

use super::agent_api::{self, Event, Handler, Reply, Request, Subscribers};

const INSTALL_POLL: Duration = Duration::from_secs(30);
/// Lets the reply to `updateInstall` reach the window before the agent exits.
const EXIT_DELAY: Duration = Duration::from_millis(500);

struct AgentEvents {
    subscribers: Arc<Subscribers>,
    pin: Mutex<Option<String>>,
}

impl AgentEvents {
    fn pin(&self) -> MutexGuard<'_, Option<String>> {
        self.pin.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl HostEvents for AgentEvents {
    fn pin_shown(&self, pin: &str) {
        if self.subscribers.is_empty() {
            log::warn!("Pairing requested, but no window shows the code: sign in on the host to pair");
        } else {
            log::info!("Pairing requested: code shown in the window");
        }
        *self.pin() = Some(pin.to_owned());
        self.subscribers.send(&Event::Pin { pin: pin.to_owned() });
    }

    fn pairing_ended(&self) {
        *self.pin() = None;
        self.subscribers.send(&Event::PairingEnded);
    }

    fn status_changed(&self) {
        self.subscribers.send(&Event::StatusChanged);
    }

    fn host_stats(&self, stats: &HostStats) {
        self.subscribers.send(&Event::Stats { stats: *stats });
    }
}

struct Agent {
    service: Arc<HostService>,
    updater: Arc<Updater>,
    events: Arc<AgentEvents>,
}

/// Returns the process's exit code.
pub fn run() -> i32 {
    let paths = HostPaths::machine();
    miroar_logging::init(Side::Host, paths.logs.clone());
    log::info!("Miroar host {} started with Windows", env!("CARGO_PKG_VERSION"));
    prepare_system();
    let code = match start(paths) {
        Ok(()) => {
            super::boot::wait_for_stop();
            log::info!("Host stopped by the service");
            0
        }
        Err(error) => {
            log::error!("Cannot start the host: {error}");
            1
        }
    };
    miroar_logging::flush();
    code
}

#[cfg(windows)]
fn prepare_system() {
    if let Err(error) = miroar_server::windows::boot::prepare_machine_dir() {
        log::warn!("Cannot check the permissions of the host's folder: {error}");
    }
    miroar_server::windows::desktop::follow_input_desktop();
}

#[cfg(not(windows))]
fn prepare_system() {}

fn start(paths: HostPaths) -> Result<(), String> {
    let mut config =
        ServerConfig::load(&paths.config).unwrap_or_else(|error| ServerConfig::after_error(&paths.config, &error));
    config.test_pattern |= !cfg!(windows);
    let subscribers = Arc::new(Subscribers::default());
    let events = Arc::new(AgentEvents { subscribers: subscribers.clone(), pin: Mutex::default() });
    let store = ServerStore::open_sealed(Some(paths.store.clone()), paths.sealing);
    let service = HostService::start(config, Some(paths.config.clone()), store, events.clone())?;
    let updater = start_updater(&subscribers);
    super::restore_channel(&service, &updater);
    let updates = AgentUpdates { service: Arc::downgrade(&service), updater: updater.clone() };
    service.server().set_updates(Arc::new(updates));
    let api = paths.api.clone();
    let agent = Arc::new(Agent { service, updater, events });
    let handler: Handler = {
        let agent = agent.clone();
        Arc::new(move |request| agent.answer(request))
    };
    agent_api::serve(&api, handler, subscribers, share_with_users)
        .map_err(|error| format!("window access: {error}"))?;
    start_auto_install(agent);
    Ok(())
}

#[cfg(windows)]
fn share_with_users(path: &std::path::Path) -> Result<(), String> {
    miroar_server::windows::boot::share_with_users(path)
}

#[cfg(not(windows))]
fn share_with_users(_path: &std::path::Path) -> Result<(), String> {
    Ok(())
}

fn start_updater(subscribers: &Arc<Subscribers>) -> Arc<Updater> {
    let updater = Updater::new(Program::app(), env!("CARGO_PKG_VERSION"));
    let subscribers = subscribers.clone();
    updater.set_listener(Box::new(move |info| {
        if let Ok(info) = serde_json::to_value(info) {
            subscribers.send(&Event::Update { info });
        }
    }));
    updater.cleanup();
    if !cfg!(debug_assertions) {
        updater.start_auto_check();
    }
    updater
}

/// A ready version installs as soon as no client is watching, if the settings allow it.
fn start_auto_install(agent: Arc<Agent>) {
    if cfg!(debug_assertions) {
        return;
    }
    let _ = thread::Builder::new().name("miroar-update-install".into()).spawn(move || {
        loop {
            thread::sleep(INSTALL_POLL);
            if agent.updater.can_auto_install()
                && agent.service.settings().auto_update
                && agent.service.server().reserve()
            {
                let _ = agent.install_update();
            }
        }
    });
}

impl Agent {
    fn answer(&self, request: Request) -> Reply {
        match request {
            Request::Hello => Reply::Hello {
                version: env!("CARGO_PKG_VERSION").to_owned(),
                exe: std::env::current_exe().unwrap_or_default(),
            },
            Request::Status => value_reply(&self.service.status()),
            Request::Pin => Reply::Pin { pin: self.events.pin().clone() },
            Request::Settings => Reply::Settings { settings: self.service.settings() },
            Request::ApplySettings { settings } => match self.service.apply_settings(settings) {
                Ok(()) => Reply::Done,
                Err(error) => Reply::failed("saveFailed", error),
            },
            Request::RetryListening => {
                self.service.retry_listening();
                Reply::Done
            }
            Request::ForgetClient { id } => {
                self.service.forget_client(&id);
                Reply::Done
            }
            Request::Check => match self.service.check() {
                Some(report) => value_reply(&report),
                None => Reply::failed("hostBusy", "a client is watching"),
            },
            Request::UpdateInfo => value_reply(&self.updater.info()),
            Request::UpdateCheck => {
                self.updater.check_in_background();
                value_reply(&self.updater.info())
            }
            Request::UpdateInstall if !self.service.server().reserve() => {
                Reply::failed("hostBusy", "a client is watching")
            }
            Request::UpdateInstall => self.install_update(),
            Request::UpdateSetChannel { channel } => {
                match super::follow_channel(&self.service, &self.updater, channel) {
                    Ok(()) => value_reply(&self.updater.info()),
                    Err(error) => Reply::failed("saveFailed", error),
                }
            }
            Request::UpdateGoBack => match self.updater.go_back() {
                Ok(true) => self.answer(Request::UpdateInstall),
                Ok(false) => Reply::Done,
                Err(error) => Reply::failed("updateFailed", error),
            },
            Request::ReadLogs { query } => Reply::Logs { page: miroar_logging::read(&query, super::LOCAL_LOG_PAGE) },
            Request::Subscribe => Reply::failed("unknown", "subscriptions have their own connection"),
        }
    }

    /// The host must already be reserved (`Server::reserve`): no client arrives during the install.
    fn install_update(&self) -> Reply {
        match install_and_exit(&self.updater) {
            Ok(()) => Reply::Done,
            Err(error) => {
                self.service.server().end_reservation();
                Reply::failed("updateFailed", error)
            }
        }
    }
}

fn install_and_exit(updater: &Updater) -> Result<(), miroar_update::Error> {
    updater.install()?;
    log::info!("Update installed: the service starts the new version");
    let _ = thread::Builder::new().name("miroar-update-exit".into()).spawn(|| {
        thread::sleep(EXIT_DELAY);
        miroar_logging::flush();
        std::process::exit(super::boot::AGENT_UPDATED);
    });
    Ok(())
}

/// The update asked by the watching client: its session keeps the host reserved until the exit.
struct AgentUpdates {
    /// Weak: the service owns the server, which owns this.
    service: Weak<HostService>,
    updater: Arc<Updater>,
}

impl HostUpdates for AgentUpdates {
    fn state(&self) -> HostUpdate {
        crate::update::host_update(&self.updater.info())
    }

    fn check(&self) {
        self.updater.check_in_background();
    }

    fn install(&self) -> Result<(), String> {
        install_and_exit(&self.updater).map_err(|error| error.to_string())
    }

    fn follow_channel(&self, channel: &str) -> Result<(), String> {
        super::follow_channel_named(&self.service, &self.updater, channel)
    }
}

fn value_reply(value: &impl serde::Serialize) -> Reply {
    match serde_json::to_value(value) {
        Ok(value) => Reply::Value { value },
        Err(error) => Reply::failed("unknown", error),
    }
}
