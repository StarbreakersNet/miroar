//! Hosts heard on the local network (mDNS). The list changes as hosts come and go, and every change
//! is reported to a callback; nothing is saved here.

use std::collections::BTreeMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::thread;

use mdns_sd::{ResolvedService, ServiceDaemon, ServiceEvent};
use miroar_protocol::PROTOCOL_VERSION;
use miroar_protocol::discovery::{KEY_ID, KEY_NAME, KEY_PROTOCOL, KEY_VERSION, SERVICE_TYPE};
use serde::Serialize;

use crate::network;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredHost {
    pub server_id: String,
    pub name: String,
    pub address: SocketAddr,
    /// Host version, for display.
    pub version: String,
    /// Same protocol as this client: otherwise the host refuses the connection.
    pub is_compatible: bool,
    /// Everything the host announces, `address` being the best of them.
    #[serde(skip)]
    pub announced: Vec<IpAddr>,
}

pub type DiscoveryHandler = Arc<dyn Fn(Vec<DiscoveredHost>) + Send + Sync>;

#[derive(Default)]
struct State {
    hosts: BTreeMap<String, DiscoveredHost>,
    /// Addresses on this interface come first.
    interface: Option<String>,
}

type Found = Arc<Mutex<State>>;

pub struct Discovery {
    daemon: ServiceDaemon,
    found: Found,
    on_change: DiscoveryHandler,
}

impl Discovery {
    /// `None` when the network refuses: hosts can still be added by their address.
    /// `interface`: the one chosen in the settings, whose addresses are preferred.
    pub fn start(on_change: DiscoveryHandler, interface: Option<String>) -> Option<Self> {
        let daemon =
            ServiceDaemon::new().inspect_err(|error| log::warn!("Automatic discovery unavailable: {error}")).ok()?;
        let events = daemon
            .browse(SERVICE_TYPE)
            .inspect_err(|error| log::warn!("Cannot search the local network for hosts: {error}"))
            .ok()?;
        let found = Arc::new(Mutex::new(State { hosts: BTreeMap::new(), interface }));
        let list = found.clone();
        let notify = on_change.clone();
        let spawned = thread::Builder::new().name("miroar-discovery".to_owned()).spawn(move || {
            while let Ok(event) = events.recv() {
                if apply(&list, event) {
                    notify(snapshot(&list));
                }
            }
        });
        if let Err(error) = spawned {
            log::warn!("Automatic discovery unavailable: {error}");
            let _ = daemon.shutdown();
            return None;
        }
        Some(Self { daemon, found, on_change })
    }

    pub fn hosts(&self) -> Vec<DiscoveredHost> {
        snapshot(&self.found)
    }

    /// Chooses again the address of every host heard, toward this interface first.
    pub fn set_interface(&self, interface: Option<String>) {
        let is_changed = {
            let mut state = lock(&self.found);
            state.interface = interface;
            let networks = preferred_networks(state.interface.as_deref());
            let mut is_changed = false;
            for host in state.hosts.values_mut() {
                is_changed |= choose_address(host, &networks);
            }
            is_changed
        };
        if is_changed {
            (self.on_change)(snapshot(&self.found));
        }
    }
}

impl Drop for Discovery {
    fn drop(&mut self) {
        let _ = self.daemon.shutdown();
    }
}

fn lock(found: &Found) -> std::sync::MutexGuard<'_, State> {
    found.lock().unwrap_or_else(|e| e.into_inner())
}

fn snapshot(found: &Found) -> Vec<DiscoveredHost> {
    lock(found).hosts.values().cloned().collect()
}

/// Whether the list changed.
fn apply(found: &Found, event: ServiceEvent) -> bool {
    let mut state = lock(found);
    let networks = preferred_networks(state.interface.as_deref());
    let found = &mut state.hosts;
    match event {
        ServiceEvent::ServiceResolved(service) => {
            let Some(host) = host_of(&service, &networks) else {
                return false;
            };
            if found.get(&service.fullname) == Some(&host) {
                return false;
            }
            log::info!("Host {:?} found on the local network at {}", host.name, host.address);
            found.insert(service.fullname.clone(), host);
            true
        }
        ServiceEvent::ServiceRemoved(_, fullname) => match found.remove(&fullname) {
            Some(host) => {
                log::info!("Host {:?} left the local network", host.name);
                true
            }
            None => false,
        },
        _ => false,
    }
}

/// The chosen interface's networks; all of this client's without a choice, or while it is missing.
fn preferred_networks(interface: Option<&str>) -> Vec<(Ipv4Addr, Ipv4Addr)> {
    Some(network::ipv4_networks(interface))
        .filter(|networks| !networks.is_empty())
        .unwrap_or_else(|| network::ipv4_networks(None))
}

/// Whether the address changed.
fn choose_address(host: &mut DiscoveredHost, networks: &[(Ipv4Addr, Ipv4Addr)]) -> bool {
    let Some(ip) = best_address(host.announced.iter().copied(), networks) else {
        return false;
    };
    let address = SocketAddr::new(ip, host.address.port());
    std::mem::replace(&mut host.address, address) != address
}

fn host_of(service: &ResolvedService, networks: &[(Ipv4Addr, Ipv4Addr)]) -> Option<DiscoveredHost> {
    let property = |key: &str| service.get_property_val_str(key).unwrap_or_default().to_owned();
    let server_id = property(KEY_ID);
    if server_id.is_empty() {
        return None;
    }
    let announced: Vec<IpAddr> = service.addresses.iter().map(|address| address.to_ip_addr()).collect();
    let ip = best_address(announced.iter().copied(), networks)?;
    let name = Some(property(KEY_NAME)).filter(|name| !name.is_empty()).unwrap_or_else(|| service.host.clone());
    Some(DiscoveredHost {
        server_id,
        name,
        address: SocketAddr::new(ip, service.port),
        version: property(KEY_VERSION),
        is_compatible: property(KEY_PROTOCOL) == PROTOCOL_VERSION.to_string(),
        announced,
    })
}

/// A host announces all its addresses (VPN, virtual adapters…): the one on one of `networks` (the
/// chosen interface's, or all of this client's) comes first, then IPv4, then IPv6. Link-local IPv6
/// needs an interface: left out.
fn best_address(addresses: impl Iterator<Item = IpAddr>, networks: &[(Ipv4Addr, Ipv4Addr)]) -> Option<IpAddr> {
    let is_local = |ip: &IpAddr| network::is_on_network(*ip, networks);
    addresses
        .filter(|ip| !ip.is_loopback() && !matches!(ip, IpAddr::V6(v6) if v6.is_unicast_link_local()))
        .min_by_key(|ip| (!is_local(ip), !ip.is_ipv4(), *ip))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(text: &str) -> IpAddr {
        text.parse().unwrap()
    }

    #[test]
    fn prefers_the_client_network() {
        let networks = [(Ipv4Addr::new(192, 168, 1, 30), Ipv4Addr::new(255, 255, 255, 0))];
        let announced = [ip("172.28.80.1"), ip("100.101.102.103"), ip("192.168.1.20"), ip("fd00::20")];
        assert_eq!(best_address(announced.into_iter(), &networks), Some(ip("192.168.1.20")));
    }

    #[test]
    fn the_chosen_interface_moves_the_address() {
        let mut host = DiscoveredHost {
            server_id: "id".into(),
            name: "Host".into(),
            address: SocketAddr::new(ip("192.168.1.20"), 47300),
            version: String::new(),
            is_compatible: true,
            announced: vec![ip("192.168.1.20"), ip("10.10.0.1")],
        };
        let direct_link = [(Ipv4Addr::new(10, 10, 0, 2), Ipv4Addr::new(255, 255, 255, 0))];
        assert!(choose_address(&mut host, &direct_link));
        assert_eq!(host.address, SocketAddr::new(ip("10.10.0.1"), 47300));
        assert!(!choose_address(&mut host, &direct_link));
    }

    #[test]
    fn falls_back_to_ipv4_then_ipv6() {
        assert_eq!(best_address([ip("fd00::20"), ip("10.0.0.2")].into_iter(), &[]), Some(ip("10.0.0.2")));
        assert_eq!(best_address([ip("fe80::1"), ip("fd00::20")].into_iter(), &[]), Some(ip("fd00::20")));
        assert_eq!(best_address([ip("127.0.0.1"), ip("fe80::1")].into_iter(), &[]), None);
    }
}
