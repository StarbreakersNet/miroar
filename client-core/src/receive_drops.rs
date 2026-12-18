//! Datagrams the client's system dropped before the session could read them.

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ReceiveDrops {
    /// Every UDP socket of the system: arrived while the socket's queue was full.
    pub socket_full: u64,
    /// Dropped or in error at the network interfaces' input.
    pub interfaces: u64,
}

impl ReceiveDrops {
    pub fn since(&self, earlier: &Self) -> Self {
        Self {
            socket_full: self.socket_full.saturating_sub(earlier.socket_full),
            interfaces: self.interfaces.saturating_sub(earlier.interfaces),
        }
    }
}

/// System-wide counters since boot, where the system offers them.
pub fn read() -> Option<ReceiveDrops> {
    #[cfg(target_os = "macos")]
    return crate::macos::net::receive_drops();
    #[cfg(not(target_os = "macos"))]
    None
}
