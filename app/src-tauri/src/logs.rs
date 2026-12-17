//! Logs page: this app's own history, read here; in client mode, also the host's, asked
//! through the current session.

use miroar_client_core::protocol::logs::{LogPage, LogQuery};
use serde::Deserialize;
use tauri::AppHandle;

use tauri::Manager;

use crate::commands::CommandError;
use crate::host::HostState;
use crate::session;

/// Own files: larger pages than those going over the network.
const LOCAL_PAGE_BYTES: usize = 128 * 1024;

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LogSide {
    Client,
    Host,
}

#[tauri::command]
pub async fn read_logs(side: LogSide, query: LogQuery, app: AppHandle) -> Result<LogPage, CommandError> {
    let is_host = app.try_state::<HostState>().is_some();
    match side {
        LogSide::Client if !is_host => Ok(miroar_logging::read(&query, LOCAL_PAGE_BYTES)),
        LogSide::Host if is_host => Ok(miroar_logging::read(&query, LOCAL_PAGE_BYTES)),
        LogSide::Client => Err(CommandError::new("unknown", "no client logs in host mode")),
        LogSide::Host => {
            let session = session::current(&app).ok_or_else(|| CommandError::new("notConnected", "no host session"))?;
            tauri::async_runtime::spawn_blocking(move || session.read_host_logs(query))
                .await
                .map_err(|error| CommandError::new("unknown", error))?
                .map_err(|error| CommandError::new("hostLogsUnavailable", error))
        }
    }
}
