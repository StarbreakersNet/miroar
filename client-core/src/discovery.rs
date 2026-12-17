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
}

pub type DiscoveryHandler = Arc<dyn Fn(Vec<DiscoveredHost>) + Send + Sync>;

type Found = Arc<Mutex<BTreeMap<String, DiscoveredHost>>>;

pub struct Discovery {
    daemon: ServiceDaemon,
    found: Found,
}

impl Discovery {
    /// `None` when the network refuses: hosts can still be added by their address.
    pub fn start(on_change: DiscoveryHandler) -> Option<Self> {
        let daemon =
            ServiceDaemon::new().inspect_err(|error| log::warn!("Automatic discovery unavailable: {error}")).ok()?;
        let events = daemon
            .browse(SERVICE_TYPE)
            .inspect_err(|error| log::warn!("Cannot search the local network for hosts: {error}"))
            .ok()?;
        let found = Found::default();
        let list = found.clone();
        let spawned = thread::Builder::new().name("miroar-discovery".to_owned()).spawn(move || {
            while let Ok(event) = events.recv() {
                if apply(&list, event) {
                    on_change(snapshot(&list));
                }
            }
        });
        if let Err(error) = spawned {
            log::warn!("Automatic discovery unavailable: {error}");
            let _ = daemon.shutdown();
            return None;
        }
        Some(Self { daemon, found })
    }

    pub fn hosts(&self) -> Vec<DiscoveredHost> {
        snapshot(&self.found)
    }
}

impl Drop for Discovery {
    fn drop(&mut self) {
        let _ = self.daemon.shutdown();
    }
}

fn snapshot(found: &Found) -> Vec<DiscoveredHost> {
    found.lock().unwrap_or_else(|e| e.into_inner()).values().cloned().collect()
}

/// Whether the list changed.
fn apply(found: &Found, event: ServiceEvent) -> bool {
    let mut found = found.lock().unwrap_or_else(|e| e.into_inner());
    match event {
        ServiceEvent::ServiceResolved(service) => {
            let Some(host) = host_of(&service) else {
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

fn host_of(service: &ResolvedService) -> Option<DiscoveredHost> {
    let property = |key: &str| service.get_property_val_str(key).unwrap_or_default().to_owned();
    let server_id = property(KEY_ID);
    if server_id.is_empty() {
        return None;
    }
    let ip = best_address(service.addresses.iter().map(|address| address.to_ip_addr()), &local_networks())?;
    let name = Some(property(KEY_NAME)).filter(|name| !name.is_empty()).unwrap_or_else(|| service.host.clone());
    Some(DiscoveredHost {
        server_id,
        name,
        address: SocketAddr::new(ip, service.port),
        version: property(KEY_VERSION),
        is_compatible: property(KEY_PROTOCOL) == PROTOCOL_VERSION.to_string(),
    })
}

/// This client's IPv4 networks (address, mask).
fn local_networks() -> Vec<(Ipv4Addr, Ipv4Addr)> {
    if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|interface| match interface.addr {
            if_addrs::IfAddr::V4(v4) if !v4.ip.is_loopback() => Some((v4.ip, v4.netmask)),
            _ => None,
        })
        .collect()
}

/// A host announces all its addresses (VPN, virtual adapters…): the one on a network of this client
/// comes first, then IPv4, then IPv6. Link-local IPv6 needs an interface: left out.
fn best_address(addresses: impl Iterator<Item = IpAddr>, networks: &[(Ipv4Addr, Ipv4Addr)]) -> Option<IpAddr> {
    let is_local = |ip: &IpAddr| match ip {
        IpAddr::V4(v4) => {
            networks.iter().any(|(own, mask)| own.to_bits() & mask.to_bits() == v4.to_bits() & mask.to_bits())
        }
        IpAddr::V6(_) => false,
    };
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
    fn falls_back_to_ipv4_then_ipv6() {
        assert_eq!(best_address([ip("fd00::20"), ip("10.0.0.2")].into_iter(), &[]), Some(ip("10.0.0.2")));
        assert_eq!(best_address([ip("fe80::1"), ip("fd00::20")].into_iter(), &[]), Some(ip("fd00::20")));
        assert_eq!(best_address([ip("127.0.0.1"), ip("fe80::1")].into_iter(), &[]), None);
    }
}
