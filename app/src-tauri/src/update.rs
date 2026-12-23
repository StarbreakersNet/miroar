//! App updates: relays miroar-update to the front end (`update-state` event). The client
//! installs on its button or when it closes; the host also installs on its own once no
//! client is watching (see `host`).

use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::Arc;

use miroar_client_core::protocol::control::{HostUpdate, HostUpdateState};
use miroar_update::{Channel, Info, Program, State as UpdateState, Updater};
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::commands::{CommandError, Store};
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
            crate::host_update::ask_host_to_check(&app);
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

/// At startup. A beta or an alpha installed by hand saves its channel: its user stays on it once
/// they get the stable of the same number.
pub fn restore_channel(updater: &Updater, saved: Option<&str>, save: impl FnOnce(&str)) {
    if let Some(channel) = saved.and_then(|name| name.parse().ok()) {
        updater.set_channel(channel);
    } else if saved.is_none() && updater.channel() != Channel::Stable {
        save(updater.channel().name());
    }
}

pub fn restore_client_channel(app: &AppHandle) {
    let mut store = app.state::<Store>().inner().lock();
    let saved = store.update_channel().map(str::to_owned);
    restore_channel(&app.state::<AppUpdater>().0, saved.as_deref(), |channel| store.set_update_channel(channel));
}

/// What a watching client shows of the host's update.
pub fn host_update(info: &Info) -> HostUpdate {
    let state = match &info.state {
        UpdateState::Idle => HostUpdateState::Idle,
        UpdateState::Checking => HostUpdateState::Checking,
        UpdateState::UpToDate => HostUpdateState::UpToDate,
        UpdateState::Available { version, .. } => HostUpdateState::Available { version: version.clone() },
        UpdateState::Downloading { version, done, total, .. } => {
            HostUpdateState::Downloading { version: version.clone(), percent: percent(*done, *total) }
        }
        UpdateState::Ready { version, .. } => HostUpdateState::Ready { version: version.clone() },
        UpdateState::Installing { version } => HostUpdateState::Installing { version: version.clone() },
        UpdateState::Failed { error } => HostUpdateState::Failed { kind: error_code(error.kind) },
    };
    HostUpdate { current: info.current.to_owned(), state, channel: Some(info.channel.name().to_owned()) }
}

fn percent(done: u64, total: u64) -> u8 {
    (done.min(total) * 100).checked_div(total).map_or(0, |percent| percent as u8)
}

fn error_code(kind: miroar_update::ErrorKind) -> String {
    serde_json::to_value(kind).ok().and_then(|value| value.as_str().map(str::to_owned)).unwrap_or_default()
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
        crate::host_update::check_with_host(&app);
        Ok(serde_json::to_value(updater.0.info())?)
    })
}

/// Saved, then the new channel's version is looked for at once.
#[tauri::command]
pub fn update_set_channel(
    channel: Channel,
    app: AppHandle,
    updater: State<'_, AppUpdater>,
) -> Result<Value, CommandError> {
    agent_update(&app, &Request::UpdateSetChannel { channel }).unwrap_or_else(|| {
        if let Some(service) = app.try_state::<HostState>().as_deref().and_then(HostState::service) {
            host::follow_channel(service, &updater.0, channel)
                .map_err(|error| CommandError::new("saveFailed", error))?;
        } else {
            app.state::<Store>().inner().lock().set_update_channel(channel.name());
            updater.0.switch_channel(channel);
        }
        Ok(serde_json::to_value(updater.0.info())?)
    })
}

/// Downloads the channel's older version, then installs it like an update.
#[tauri::command]
pub async fn update_go_back(app: AppHandle) -> Result<(), CommandError> {
    tauri::async_runtime::spawn_blocking(move || go_back(&app))
        .await
        .map_err(|error| CommandError::new("unknown", error))?
}

fn go_back(app: &AppHandle) -> Result<(), CommandError> {
    if let Some(reply) = agent_update(app, &Request::UpdateGoBack) {
        return reply.map(drop);
    }
    let updater = app.state::<AppUpdater>();
    if updater.0.go_back().map_err(|error| CommandError::new("updateFailed", error))? {
        update_install(app.clone(), updater)?;
    }
    Ok(())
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

#[cfg(test)]
mod tests {
    use miroar_update::{Error, ErrorKind};

    use super::*;

    fn info(state: UpdateState) -> Info {
        Info {
            state,
            current: "0.3.1",
            checked_at: None,
            can_install: true,
            channel: Channel::Stable,
            current_notes: None,
            go_back_version: None,
            releases_url: String::new(),
        }
    }

    #[test]
    fn the_client_sees_the_host_update_in_short() {
        let downloading =
            UpdateState::Downloading { version: "0.4.0".into(), notes: "x".repeat(9000), done: 50, total: 200 };
        let update = host_update(&info(downloading));
        assert_eq!((update.current.as_str(), update.channel.as_deref()), ("0.3.1", Some("stable")));
        assert_eq!(update.state, HostUpdateState::Downloading { version: "0.4.0".into(), percent: 25 });
        let failed = UpdateState::Failed { error: Error::new(ErrorKind::ChecksumMismatch, "detail") };
        assert_eq!(host_update(&info(failed)).state, HostUpdateState::Failed { kind: "checksumMismatch".into() });
        assert_eq!(percent(10, 0), 0);
    }

    fn restored(current: &'static str, saved: Option<&str>) -> (Channel, Option<String>) {
        let updater = Updater::new(Program::Manual, current);
        let mut kept = None;
        restore_channel(&updater, saved, |channel| kept = Some(channel.to_owned()));
        (updater.channel(), kept)
    }

    #[test]
    fn the_saved_channel_comes_back_or_the_installed_one() {
        assert_eq!(restored("0.12.0-beta.1", Some("stable")), (Channel::Stable, None));
        assert_eq!(restored("0.11.0", Some("beta")), (Channel::Beta, None));
        assert_eq!(restored("0.11.0", None), (Channel::Stable, None));
        assert_eq!(restored("0.12.0-beta.1", None), (Channel::Beta, Some("beta".into())));
        assert_eq!(restored("0.11.0", Some("nightly")), (Channel::Stable, None));
    }
}
