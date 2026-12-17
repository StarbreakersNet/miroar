//! Client updates: relays miroar-update to the front end (`update-state` event).

use std::sync::Arc;

use miroar_update::{Info, Program, State as UpdateState, Updater};
use tauri::{AppHandle, Emitter, State};

use crate::commands::CommandError;

pub struct ClientUpdater(Arc<Updater>);

impl ClientUpdater {
    pub fn start(app: &AppHandle) -> Self {
        let updater = Updater::new(Program::client(), env!("CARGO_PKG_VERSION"));
        let app = app.clone();
        updater.set_listener(Box::new(move |info| {
            let _ = app.emit("update-state", info);
        }));
        updater.cleanup();
        if !cfg!(debug_assertions) {
            updater.start_auto_check();
        }
        Self(updater)
    }

    /// On close: a ready version gets installed, it will be launched next time.
    pub fn install_on_exit(&self) {
        if matches!(self.0.state(), UpdateState::Ready { .. }) {
            let _ = self.0.install();
        }
    }
}

#[tauri::command]
pub fn update_info(updater: State<'_, ClientUpdater>) -> Info {
    updater.0.info()
}

#[tauri::command]
pub fn update_check(updater: State<'_, ClientUpdater>) -> Info {
    updater.0.check_in_background();
    updater.0.info()
}

#[tauri::command]
pub fn update_install(app: AppHandle, updater: State<'_, ClientUpdater>) -> Result<(), CommandError> {
    let target = updater.0.install().map_err(|error| CommandError::new("updateFailed", error))?;
    if let Err(error) = miroar_update::relaunch(&target, &[]) {
        log::error!("Cannot relaunch {target:?}: {error}");
    }
    app.exit(0);
    Ok(())
}
