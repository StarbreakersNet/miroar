//! The client's network interfaces: the one the stream goes through can be chosen, for example a
//! direct cable to the host or a VPN rather than the route to the internet.

use std::io;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream, UdpSocket};
use std::time::Duration;

pub use miroar_protocol::network::NetworkInterface;
use socket2::{Domain, Protocol, SockRef, Socket, Type};

/// Where sockets bound to a chosen interface start from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Binding {
    pub address: IpAddr,
    /// The system's interface index, to hold sockets to it where the system allows.
    pub index: Option<u32>,
}

/// The interfaces that are up, by name.
pub fn interfaces() -> Vec<NetworkInterface> {
    miroar_protocol::network::group(
        system_interfaces().into_iter().map(|interface| (interface.name.clone(), interface.ip())),
    )
}

/// The address of `interface` to reach `target` from, of the same family; `None` without one.
pub fn binding(interface: &str, target: IpAddr) -> Option<Binding> {
    let candidates = system_interfaces().into_iter().filter(|candidate| candidate.name == interface);
    candidates
        .map(|candidate| Binding { address: candidate.ip(), index: candidate.index })
        .find(|binding| is_usable_toward(binding.address, target))
}

/// IPv4 networks (address, mask) of `interface`, or of every interface for `None`.
pub fn ipv4_networks(interface: Option<&str>) -> Vec<(Ipv4Addr, Ipv4Addr)> {
    system_interfaces()
        .into_iter()
        .filter(|candidate| interface.is_none_or(|name| candidate.name == name))
        .filter_map(|candidate| match candidate.addr {
            if_addrs::IfAddr::V4(v4) if !v4.ip.is_loopback() => Some((v4.ip, v4.netmask)),
            _ => None,
        })
        .collect()
}

pub fn is_on_network(ip: IpAddr, networks: &[(Ipv4Addr, Ipv4Addr)]) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            networks.iter().any(|(own, mask)| own.to_bits() & mask.to_bits() == v4.to_bits() & mask.to_bits())
        }
        IpAddr::V6(_) => false,
    }
}

pub fn connect(target: SocketAddr, binding: Binding, timeout: Duration) -> io::Result<TcpStream> {
    let socket = Socket::new(Domain::for_address(target), Type::STREAM, Some(Protocol::TCP))?;
    hold_to_interface(&SockRef::from(&socket), binding)?;
    socket.bind(&SocketAddr::new(binding.address, 0).into())?;
    socket.connect_timeout(&target.into(), timeout)?;
    Ok(socket.into())
}

pub fn bind_udp(binding: Binding) -> io::Result<UdpSocket> {
    let socket = UdpSocket::bind((binding.address, 0))?;
    hold_to_interface(&SockRef::from(&socket), binding)?;
    Ok(socket)
}

fn system_interfaces() -> Vec<if_addrs::Interface> {
    let interfaces = if_addrs::get_if_addrs().unwrap_or_default();
    interfaces.into_iter().filter(|interface| interface.oper_status != if_addrs::IfOperStatus::Down).collect()
}

fn is_usable_toward(address: IpAddr, target: IpAddr) -> bool {
    match (address, target) {
        (IpAddr::V4(_), IpAddr::V4(_)) => true,
        (IpAddr::V6(address), IpAddr::V6(target)) => address.is_unicast_link_local() == target.is_unicast_link_local(),
        _ => false,
    }
}

/// A source address alone does not choose the way out on macOS: the socket is also bound to the
/// interface, otherwise datagrams could leave by the default route.
fn hold_to_interface(socket: &SockRef<'_>, binding: Binding) -> io::Result<()> {
    #[cfg(target_os = "macos")]
    return crate::macos::net::hold_to_interface(socket, binding);
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (socket, binding);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(text: &str) -> IpAddr {
        text.parse().unwrap()
    }

    #[test]
    fn same_family_only() {
        assert!(is_usable_toward(ip("10.10.0.2"), ip("10.10.0.1")));
        assert!(!is_usable_toward(ip("10.10.0.2"), ip("fd00::1")));
        assert!(!is_usable_toward(ip("fe80::2"), ip("fd00::1")));
        assert!(is_usable_toward(ip("fd00::2"), ip("fd00::1")));
    }

    #[test]
    fn matches_networks() {
        let networks = [(Ipv4Addr::new(10, 10, 0, 2), Ipv4Addr::new(255, 255, 255, 0))];
        assert!(is_on_network(ip("10.10.0.1"), &networks));
        assert!(!is_on_network(ip("192.168.1.20"), &networks));
        assert!(!is_on_network(ip("fd00::1"), &networks));
    }

    #[test]
    fn a_missing_interface_gives_nothing() {
        assert_eq!(binding("no-such-interface", ip("10.10.0.1")), None);
        assert!(ipv4_networks(Some("no-such-interface")).is_empty());
    }
}
