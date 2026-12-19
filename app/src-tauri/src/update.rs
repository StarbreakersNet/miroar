//! App updates: relays miroar-update to the front end (`update-state` event). The client
//! installs on its button or when it closes; the host also installs on its own once no
//! client is watching (see `host`).

use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::Arc;

use miroar_update::{Program, State as UpdateState, Updater};
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::commands::CommandError;
use crate::host::agent_api::Request;
use crate::host::{self, HostState};

pub const EVENT_STATE: &str = "update-state";

pub struct AppUpdater(Arc<Updater>);

impl AppUpdater {
    /// `is_checking`: off for the window of the host started with Windows, whose agent updates.
    pub fn start(app: &AppHandle, is_checking: bool) -> Self {
        let updater = Updater::new(Program::app(), env!("CARGO_PKG_VERSION"));
        let app = app.clone();
        updater.set_listener(Box::new(move |info| {
            let _ = app.emit(EVENT_STATE, info);
        }));
        updater.cleanup();
        if is_checking && !cfg!(debug_assertions) {
            updater.start_auto_check();
        }
        Self(updater)
    }

    pub fn updater(&self) -> Arc<Updater> {
        self.0.clone()
    }

    /// On close: a ready version gets installed, it will be launched next time.
    pub fn install_on_exit(&self) {
        if matches!(self.0.state(), UpdateState::Ready { .. }) {
            let _ = self.0.install();
        }
    }
}

/// Launches the installed version, then quits. On the main thread: the single-instance lock
/// and the tray icon must be released first, or the new version would find this one running.
pub fn relaunch(app: &AppHandle, target: PathBuf, args: Vec<OsString>) {
    let handle = app.clone();
    let scheduled = app.run_on_main_thread(move || {
        handle.cleanup_before_exit();
        if let Err(error) = miroar_update::relaunch(&target, &args) {
            log::error!("Cannot relaunch {target:?}: {error}; start Miroar again by hand");
        }
        miroar_logging::flush();
        std::process::exit(0);
    });
    if let Err(error) = scheduled {
        log::error!("Cannot relaunch after the update: {error}");
        app.exit(0);
    }
}

/// The agent's answer, for the window of the host started with Windows.
fn agent_update(app: &AppHandle, request: &Request) -> Option<Result<Value, CommandError>> {
    app.try_state::<HostState>()?.update_request(request)
}

#[tauri::command]
pub fn update_info(app: AppHandle, updater: State<'_, AppUpdater>) -> Result<Value, CommandError> {
    agent_update(&app, &Request::UpdateInfo).unwrap_or_else(|| Ok(serde_json::to_value(updater.0.info())?))
}

#[tauri::command]
pub fn update_check(app: AppHandle, updater: State<'_, AppUpdater>) -> Result<Value, CommandError> {
    agent_update(&app, &Request::UpdateCheck).unwrap_or_else(|| {
        updater.0.check_in_background();
        Ok(serde_json::to_value(updater.0.info())?)
    })
}

/// On the host, refused while a client is watching.
#[tauri::command]
pub fn update_install(app: AppHandle, updater: State<'_, AppUpdater>) -> Result<(), CommandError> {
    if let Some(reply) = agent_update(&app, &Request::UpdateInstall) {
        return reply.map(drop);
    }
    if let Some(service) = app.try_state::<HostState>().as_deref().and_then(HostState::service) {
        if !service.server().reserve() {
            return Err(CommandError::new("hostBusy", "a client is watching"));
        }
        return host::install_update(&app, service, &updater.0);
    }
    let target = updater.0.install().map_err(|error| CommandError::new("updateFailed", error))?;
    relaunch(&app, target, Vec::new());
    Ok(())
}
