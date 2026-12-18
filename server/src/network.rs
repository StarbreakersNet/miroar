//! The host's network interfaces: the ones clients can be limited to, and the one toward the
//! client, with its speed and the datagrams it discarded on the way out, which the client only
//! sees as losses.

use std::net::IpAddr;

pub use miroar_protocol::network::NetworkInterface;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InterfaceCounters {
    pub name: String,
    pub link_mbps: u64,
    pub out_discards: u64,
    pub out_errors: u64,
}

pub fn interface_toward(peer: IpAddr) -> Option<InterfaceCounters> {
    #[cfg(windows)]
    return crate::windows::network::interface_toward(peer);
    #[cfg(not(windows))]
    {
        let _ = peer;
        None
    }
}

/// Connected networks where Windows' firewall drops clients unless Miroar was allowed there.
pub fn public_networks() -> Vec<String> {
    #[cfg(windows)]
    return crate::windows::network::public_networks();
    #[cfg(not(windows))]
    Vec::new()
}

/// The interfaces that are up, by name.
pub fn interfaces() -> Vec<NetworkInterface> {
    let addresses = if_addrs::get_if_addrs().unwrap_or_default();
    miroar_protocol::network::group(
        addresses
            .into_iter()
            .filter(|interface| interface.oper_status != if_addrs::IfOperStatus::Down)
            .map(|interface| (interface.name.clone(), interface.ip())),
    )
}

/// Empty when no interface has this name.
pub fn addresses_of(name: &str) -> Vec<IpAddr> {
    interfaces()
        .into_iter()
        .find(|interface| interface.name == name)
        .map(|interface| interface.addresses)
        .unwrap_or_default()
}
