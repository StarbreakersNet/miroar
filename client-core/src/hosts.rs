//! Serveurs connus du client.

use std::fmt;
use std::net::{IpAddr, SocketAddr};

use miroar_protocol::DEFAULT_PORT;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HostEntry {
    pub name: String,
    pub address: SocketAddr,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidAddress(pub String);

impl fmt::Display for InvalidAddress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "adresse invalide : {:?}", self.0)
    }
}

impl std::error::Error for InvalidAddress {}

/// Lit `192.168.1.20`, `192.168.1.20:47300` ou `[fe80::1]:47300` ; sans port, celui par défaut.
pub fn parse_address(text: &str) -> Result<SocketAddr, InvalidAddress> {
    let text = text.trim();
    text.parse::<SocketAddr>()
        .or_else(|_| text.parse::<IpAddr>().map(|ip| SocketAddr::new(ip, DEFAULT_PORT)))
        .map_err(|_| InvalidAddress(text.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_the_default_port() {
        assert_eq!(parse_address(" 192.168.1.20 ").unwrap(), SocketAddr::from(([192, 168, 1, 20], DEFAULT_PORT)));
    }

    #[test]
    fn keeps_an_explicit_port() {
        assert_eq!(parse_address("10.0.0.2:5000").unwrap(), SocketAddr::from(([10, 0, 0, 2], 5000)));
        assert_eq!(parse_address("[fe80::1]:5000").unwrap().port(), 5000);
        assert_eq!(parse_address("fe80::1").unwrap().port(), DEFAULT_PORT);
    }

    #[test]
    fn rejects_names_for_now() {
        assert_eq!(parse_address("gaming-pc"), Err(InvalidAddress("gaming-pc".into())));
    }
}
