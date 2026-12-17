//! Hosts heard on the local network, relayed to the front end. A saved host heard at a new address
//! follows it.

use std::sync::Arc;

use miroar_client_core::discovery::{DiscoveredHost, Discovery, DiscoveryHandler};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::commands::Store;

const EVENT_DISCOVERED: &str = "hosts-discovered";
const EVENT_HOSTS: &str = "hosts-changed";

pub struct LocalNetwork(Option<Discovery>);

impl LocalNetwork {
    pub fn start(app: &AppHandle) -> Self {
        let app = app.clone();
        let on_change: DiscoveryHandler = Arc::new(move |hosts: Vec<DiscoveredHost>| {
            follow_saved_hosts(&app, &hosts);
            if let Err(error) = app.emit(EVENT_DISCOVERED, &hosts) {
                log::warn!("Discovered hosts not relayed: {error}");
            }
        });
        Self(Discovery::start(on_change))
    }
}

fn follow_saved_hosts(app: &AppHandle, discovered: &[DiscoveredHost]) {
    let store = app.state::<Store>();
    let mut store = store.lock();
    let mut has_moved = false;
    for host in discovered {
        has_moved |= store.follow_host(&host.server_id, host.address);
    }
    if has_moved && let Err(error) = app.emit(EVENT_HOSTS, store.hosts()) {
        log::warn!("Saved hosts not relayed: {error}");
    }
}

#[tauri::command]
pub fn discovered_hosts(network: State<'_, LocalNetwork>) -> Vec<DiscoveredHost> {
    network.0.as_ref().map(Discovery::hosts).unwrap_or_default()
}
