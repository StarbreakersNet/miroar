//! Logs page: the client's history, read here, and the host's, asked through the current session.

use miroar_client_core::protocol::logs::{LogPage, LogQuery};
use serde::Deserialize;
use tauri::AppHandle;

use crate::commands::CommandError;
use crate::session;

/// The client reads its own files: larger pages than those going over the network.
const CLIENT_PAGE_BYTES: usize = 128 * 1024;

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LogSide {
    Client,
    Host,
}

#[tauri::command]
pub async fn read_logs(side: LogSide, query: LogQuery, app: AppHandle) -> Result<LogPage, CommandError> {
    match side {
        LogSide::Client => Ok(miroar_logging::read(&query, CLIENT_PAGE_BYTES)),
        LogSide::Host => {
            let session = session::current(&app).ok_or_else(|| CommandError::new("notConnected", "no host session"))?;
            tauri::async_runtime::spawn_blocking(move || session.read_host_logs(query))
                .await
                .map_err(|error| CommandError::new("unknown", error))?
                .map_err(|error| CommandError::new("hostLogsUnavailable", error))
        }
    }
}
