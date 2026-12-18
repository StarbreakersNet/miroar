//! Network interfaces a host or a client can be limited to, chosen by name. Each side lists its
//! own; only the grouping and the order are shared here.

use std::net::IpAddr;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkInterface {
    /// What the system calls it (`en0`, `Ethernet 2`…): the setting keeps this name.
    pub name: String,
    /// IPv4 first; never loopback or link-local IPv6.
    pub addresses: Vec<IpAddr>,
}

/// One entry per name, in the order the system lists them, without loopback or the interfaces left
/// with no usable address.
pub fn group(addresses: impl IntoIterator<Item = (String, IpAddr)>) -> Vec<NetworkInterface> {
    let mut interfaces: Vec<NetworkInterface> = Vec::new();
    for (name, address) in addresses.into_iter().filter(|(_, address)| is_usable(address)) {
        match interfaces.iter_mut().find(|interface| interface.name == name) {
            Some(interface) => interface.addresses.push(address),
            None => interfaces.push(NetworkInterface { name, addresses: vec![address] }),
        }
    }
    for interface in &mut interfaces {
        interface.addresses.sort_by_key(|address| (!address.is_ipv4(), *address));
        interface.addresses.dedup();
    }
    interfaces
}

fn is_usable(address: &IpAddr) -> bool {
    !address.is_loopback()
        && !address.is_unspecified()
        && !matches!(address, IpAddr::V6(v6) if v6.is_unicast_link_local())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, address: &str) -> (String, IpAddr) {
        (name.to_owned(), address.parse().unwrap())
    }

    #[test]
    fn groups_by_name_ipv4_first() {
        let interfaces = group([
            entry("lo0", "127.0.0.1"),
            entry("en0", "fd00::30"),
            entry("en0", "192.168.1.30"),
            entry("en5", "fe80::1"),
            entry("en5", "10.10.0.2"),
            entry("utun3", "fe80::2"),
        ]);
        assert_eq!(
            interfaces,
            [
                NetworkInterface {
                    name: "en0".into(),
                    addresses: vec!["192.168.1.30".parse().unwrap(), "fd00::30".parse().unwrap()],
                },
                NetworkInterface { name: "en5".into(), addresses: vec!["10.10.0.2".parse().unwrap()] },
            ]
        );
    }
}
