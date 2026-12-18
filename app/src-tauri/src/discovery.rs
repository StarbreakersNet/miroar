//! Hosts heard on the local network, relayed to the front end.

use std::sync::{Arc, Mutex, MutexGuard};

use miroar_client_core::discovery::{DiscoveredHost, Discovery, DiscoveryHandler};
use miroar_client_core::store::HostEntry;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::commands::Store;

const EVENT_DISCOVERED: &str = "hosts-discovered";
const EVENT_HOSTS: &str = "hosts-changed";

pub struct LocalNetwork {
    app: AppHandle,
    discovery: Mutex<Option<Discovery>>,
}

impl LocalNetwork {
    /// After the store: the network interface chosen in the settings comes from it.
    pub fn start(app: &AppHandle) -> Self {
        Self { app: app.clone(), discovery: Mutex::new(start_discovery(app)) }
    }

    /// Searches from scratch: new sockets, in case the first ones were refused (network not up
    /// yet, local network access allowed on macOS after the app started).
    pub fn restart(&self) {
        let mut discovery = self.discovery();
        *discovery = None;
        *discovery = start_discovery(&self.app);
        let hosts = discovery.as_ref().map(Discovery::hosts).unwrap_or_default();
        drop(discovery);
        relay_discovered(&self.app, &hosts);
        log::info!("Searching the local network for hosts again");
    }

    pub fn set_interface(&self, interface: Option<String>) {
        if let Some(discovery) = self.discovery().as_ref() {
            discovery.set_interface(interface);
        }
    }

    pub fn hosts(&self) -> Vec<DiscoveredHost> {
        self.discovery().as_ref().map(Discovery::hosts).unwrap_or_default()
    }

    fn discovery(&self) -> MutexGuard<'_, Option<Discovery>> {
        self.discovery.lock().unwrap_or_else(|e| e.into_inner())
    }
}

fn start_discovery(app: &AppHandle) -> Option<Discovery> {
    let interface = app.state::<Store>().lock().settings().network_interface;
    let app = app.clone();
    let on_change: DiscoveryHandler = Arc::new(move |hosts: Vec<DiscoveredHost>| relay_discovered(&app, &hosts));
    Discovery::start(on_change, interface)
}

fn relay_discovered(app: &AppHandle, hosts: &[DiscoveredHost]) {
    if let Err(error) = app.emit(EVENT_DISCOVERED, hosts) {
        log::warn!("Discovered hosts not relayed: {error}");
    }
}

/// The saved hosts changed without the front end asking (a host found at a new address).
pub fn relay_hosts(app: &AppHandle, hosts: Vec<HostEntry>) {
    if let Err(error) = app.emit(EVENT_HOSTS, hosts) {
        log::warn!("Saved hosts not relayed: {error}");
    }
}

#[tauri::command]
pub fn discovered_hosts(network: State<'_, LocalNetwork>) -> Vec<DiscoveredHost> {
    network.hosts()
}

#[tauri::command]
pub fn search_hosts(network: State<'_, LocalNetwork>) {
    network.restart();
}
