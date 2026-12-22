//! Capture boxes plugged into the client: the saved ones, those that can be added, and watching one.
//! The window hears of each box plugged in or out.

use std::sync::Arc;

use miroar_client_core::capture::{self, CaptureDevice, CaptureMode};
use miroar_client_core::store::CaptureEntry;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::commands::{CommandError, Store};
use crate::session;

const EVENT_CAPTURES: &str = "captures-changed";

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Captures {
    /// This system can read capture boxes.
    is_supported: bool,
    saved: Vec<CaptureEntry>,
    /// Plugged in and not saved, webcams included.
    found: Vec<CaptureDevice>,
}

pub fn start(app: &AppHandle) {
    let app = app.clone();
    capture::watch_devices(Arc::new(move || {
        let app = app.clone();
        tauri::async_runtime::spawn_blocking(move || {
            if let Err(error) = app.emit(EVENT_CAPTURES, read(&app)) {
                log::warn!("Capture boxes not relayed: {error}");
            }
        });
    }));
}

/// Listing the devices can take the system a moment: never on the main thread.
fn read(app: &AppHandle) -> Captures {
    let plugged = capture::devices();
    let store = app.state::<Store>();
    let store = store.lock();
    Captures {
        is_supported: capture::is_supported(),
        saved: store.captures(&plugged),
        found: store.new_captures(&plugged),
    }
}

async fn read_after(
    app: AppHandle,
    change: impl FnOnce(&AppHandle) + Send + 'static,
) -> Result<Captures, CommandError> {
    tauri::async_runtime::spawn_blocking(move || {
        change(&app);
        read(&app)
    })
    .await
    .map_err(|error| CommandError::new("unknown", error))
}

#[tauri::command]
pub async fn list_captures(app: AppHandle) -> Result<Captures, CommandError> {
    read_after(app, |_| {}).await
}

/// `device`: a box plugged in now.
#[tauri::command]
pub async fn add_capture(device: String, app: AppHandle) -> Result<Captures, CommandError> {
    read_after(app, move |app| {
        if let Some(device) = capture::devices().into_iter().find(|found| found.id == device) {
            app.state::<Store>().lock().add_capture(&device);
        }
    })
    .await
}

#[tauri::command]
pub async fn remove_capture(id: String, app: AppHandle) -> Result<Captures, CommandError> {
    read_after(app, move |app| app.state::<Store>().lock().remove_capture(&id)).await
}

#[tauri::command]
pub async fn choose_capture_mode(id: String, mode: CaptureMode, app: AppHandle) -> Result<Captures, CommandError> {
    read_after(app, move |app| app.state::<Store>().lock().choose_capture_mode(&id, mode)).await
}

/// Errors reach the window as an event, like those of a host.
#[tauri::command]
pub async fn watch_capture(id: String, app: AppHandle) {
    let _ = tauri::async_runtime::spawn_blocking(move || session::watch_capture(&app, &id, None)).await;
}
