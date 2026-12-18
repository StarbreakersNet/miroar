//! Hosts heard on the local network, relayed to the front end.

use std::sync::Arc;

use miroar_client_core::discovery::{DiscoveredHost, Discovery, DiscoveryHandler};
use miroar_client_core::store::HostEntry;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::commands::Store;

const EVENT_DISCOVERED: &str = "hosts-discovered";
const EVENT_HOSTS: &str = "hosts-changed";

pub struct LocalNetwork(Option<Discovery>);

impl LocalNetwork {
    /// After the store: the network interface chosen in the settings comes from it.
    pub fn start(app: &AppHandle) -> Self {
        let interface = app.state::<Store>().lock().settings().network_interface;
        let app = app.clone();
        let on_change: DiscoveryHandler = Arc::new(move |hosts: Vec<DiscoveredHost>| {
            if let Err(error) = app.emit(EVENT_DISCOVERED, &hosts) {
                log::warn!("Discovered hosts not relayed: {error}");
            }
        });
        Self(Discovery::start(on_change, interface))
    }

    pub fn set_interface(&self, interface: Option<String>) {
        if let Some(discovery) = &self.0 {
            discovery.set_interface(interface);
        }
    }

    pub fn hosts(&self) -> Vec<DiscoveredHost> {
        self.0.as_ref().map(Discovery::hosts).unwrap_or_default()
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
