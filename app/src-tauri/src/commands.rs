//! Commandes appelées par le front (app/src/utils/clientCore.ts). Elles relaient le cœur du client.

use std::sync::Mutex;

use miroar_client_core::capabilities;
use miroar_client_core::hosts::{self, HostEntry};
use miroar_client_core::protocol::capabilities::DecoderCapabilities;
use miroar_client_core::protocol::video::VideoFormat;
use serde::Serialize;
use tauri::State;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    version: &'static str,
    os: &'static str,
    capabilities: DecoderCapabilities,
    default_format: VideoFormat,
}

/// Erreur rendue au front, qui affiche le texte traduit de `kind`.
#[derive(Serialize)]
pub struct CommandError {
    kind: &'static str,
    message: String,
}

#[derive(Default)]
pub struct Hosts(Mutex<Vec<HostEntry>>);

impl Hosts {
    fn list(&self) -> std::sync::MutexGuard<'_, Vec<HostEntry>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

#[tauri::command]
pub fn app_info() -> AppInfo {
    AppInfo {
        version: env!("CARGO_PKG_VERSION"),
        os: std::env::consts::OS,
        capabilities: capabilities::detect(),
        default_format: VideoFormat::default(),
    }
}

#[tauri::command]
pub fn list_hosts(hosts: State<'_, Hosts>) -> Vec<HostEntry> {
    hosts.list().clone()
}

#[tauri::command]
pub fn add_host(name: String, address: String, hosts: State<'_, Hosts>) -> Result<Vec<HostEntry>, CommandError> {
    let address = hosts::parse_address(&address)
        .map_err(|error| CommandError { kind: "invalidAddress", message: error.to_string() })?;
    let mut list = hosts.list();
    list.retain(|host| host.address != address);
    list.push(HostEntry { name: name.trim().to_owned(), address });
    Ok(list.clone())
}

#[tauri::command]
pub fn remove_host(address: String, hosts: State<'_, Hosts>) -> Vec<HostEntry> {
    let mut list = hosts.list();
    list.retain(|host| host.address.to_string() != address);
    list.clone()
}
