//! The host's network interface toward the client: its speed, and the datagrams it
//! discarded on the way out, which the client only sees as losses.

use std::net::IpAddr;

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
