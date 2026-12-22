//! Server addresses, and finding a host from what a command names.

use std::fmt;
use std::net::{IpAddr, SocketAddr};

use miroar_protocol::DEFAULT_PORT;
use miroar_protocol::video::HostDisplay;

use crate::discovery::DiscoveredHost;
use crate::store::HostEntry;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidAddress(pub String);

impl fmt::Display for InvalidAddress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid address: {:?}", self.0)
    }
}

impl std::error::Error for InvalidAddress {}

/// Reads `192.168.1.20`, `192.168.1.20:47300` or `[fe80::1]:47300`; without a port, the default one.
pub fn parse_address(text: &str) -> Result<SocketAddr, InvalidAddress> {
    let text = text.trim();
    text.parse::<SocketAddr>()
        .or_else(|_| text.parse::<IpAddr>().map(|ip| SocketAddr::new(ip, DEFAULT_PORT)))
        .map_err(|_| InvalidAddress(text.to_owned()))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FoundHost {
    Saved(SocketAddr),
    /// Announced on the local network and not saved yet.
    Announced(DiscoveredHost),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LookupError {
    Unknown(String),
    /// Several saved hosts have this name: their addresses.
    Ambiguous(String, Vec<SocketAddr>),
}

impl fmt::Display for LookupError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unknown(query) => write!(f, "no saved or announced host is named {query:?}"),
            Self::Ambiguous(query, addresses) => {
                let addresses: Vec<String> = addresses.iter().map(SocketAddr::to_string).collect();
                write!(f, "several hosts are named {query:?}, give its address: {}", addresses.join(", "))
            }
        }
    }
}

impl std::error::Error for LookupError {}

/// `query`: a host's name (case ignored), its address or its id. Saved hosts come first; an announced
/// host that is already saved under another name or address is found as the saved one.
pub fn find(query: &str, saved: &[HostEntry], announced: &[DiscoveredHost]) -> Result<FoundHost, LookupError> {
    let query = query.trim();
    let address = parse_address(query).ok();
    let is_named = |name: &str| name.trim().to_lowercase() == query.to_lowercase();
    let named: Vec<&HostEntry> = saved.iter().filter(|host| is_named(&host.name)).collect();
    if let [host] = named.as_slice() {
        return Ok(FoundHost::Saved(host.address));
    }
    if named.len() > 1 {
        return Err(LookupError::Ambiguous(query.to_owned(), named.iter().map(|host| host.address).collect()));
    }
    let is_saved_as = |host: &HostEntry, id: Option<&str>, at: Option<SocketAddr>| {
        (id.is_some() && host.server_id.as_deref() == id) || Some(host.address) == at
    };
    if let Some(host) = saved.iter().find(|host| is_saved_as(host, Some(query), address)) {
        return Ok(FoundHost::Saved(host.address));
    }
    let found =
        announced.iter().find(|host| is_named(&host.name) || host.server_id == query || Some(host.address) == address);
    match found {
        Some(found) => {
            Ok(match saved.iter().find(|host| is_saved_as(host, Some(&found.server_id), Some(found.address))) {
                Some(host) => FoundHost::Saved(host.address),
                None => FoundHost::Announced(found.clone()),
            })
        }
        None => Err(LookupError::Unknown(query.to_owned())),
    }
}

/// Whether `query` names `host`: its name or the one the user gave it for the commands (case ignored),
/// its address or its id.
pub fn is_named(query: &str, host: &HostEntry) -> bool {
    let query = query.trim();
    let is_same = |name: &str| name.trim().to_lowercase() == query.to_lowercase();
    is_same(&host.name)
        || host.action_name.as_deref().is_some_and(is_same)
        || host.server_id.as_deref() == Some(query)
        || parse_address(query).is_ok_and(|address| address == host.address)
}

/// `query`: the display's number in the app's list (from 1), its name or its id. Case is ignored, even
/// for the id: Windows' functions do not all write a monitor's path the same way.
pub fn find_display<'a>(query: &str, displays: &'a [HostDisplay]) -> Option<&'a HostDisplay> {
    let query = query.trim();
    let by_number = query.parse::<usize>().ok().and_then(|number| displays.get(number.checked_sub(1)?));
    by_number
        .or_else(|| displays.iter().find(|display| display.id.eq_ignore_ascii_case(query)))
        .or_else(|| displays.iter().find(|display| display.name.to_lowercase() == query.to_lowercase()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use miroar_protocol::video::Resolution;

    fn saved(name: &str, address: &str, server_id: Option<&str>) -> HostEntry {
        HostEntry {
            name: name.into(),
            address: address.parse().unwrap(),
            server_id: server_id.map(str::to_owned),
            is_paired: server_id.is_some(),
            displays: Vec::new(),
            display: None,
            action_name: None,
        }
    }

    fn announced(name: &str, address: &str, server_id: &str) -> DiscoveredHost {
        DiscoveredHost {
            server_id: server_id.into(),
            name: name.into(),
            address: address.parse().unwrap(),
            version: "0.1.0".into(),
            is_compatible: true,
            announced: Vec::new(),
        }
    }

    fn display(id: &str, name: &str) -> HostDisplay {
        HostDisplay {
            id: id.into(),
            name: name.into(),
            resolution: Resolution { width: 3840, height: 1080 },
            refresh_hz: Some(165),
            is_primary: false,
            is_hdr: false,
            can_stream: true,
        }
    }

    #[test]
    fn finds_a_saved_host_by_name_address_or_id() {
        let hosts = [saved("Tower", "192.168.1.20:47300", Some("abc")), saved("Office", "10.0.0.2:47300", None)];
        let tower = Ok(FoundHost::Saved("192.168.1.20:47300".parse().unwrap()));
        assert_eq!(find(" tower ", &hosts, &[]), tower);
        assert_eq!(find("192.168.1.20:47300", &hosts, &[]), tower);
        assert_eq!(find("abc", &hosts, &[]), tower);
        assert_eq!(find("10.0.0.2", &hosts, &[]), Ok(FoundHost::Saved("10.0.0.2:47300".parse().unwrap())));
        assert_eq!(find("Lounge", &hosts, &[]), Err(LookupError::Unknown("Lounge".into())));
    }

    #[test]
    fn a_host_answers_to_the_name_it_has_for_the_commands() {
        let tower =
            HostEntry { action_name: Some("Atelier".into()), ..saved("Tower", "192.168.1.20:47300", Some("abc")) };
        for query in ["tower", " ATELIER ", "abc", "192.168.1.20"] {
            assert!(is_named(query, &tower), "{query:?}");
        }
        assert!(!is_named("Office", &tower) && !is_named("", &tower));
    }

    #[test]
    fn two_hosts_with_one_name_need_an_address() {
        let hosts = [saved("Tower", "192.168.1.20:47300", None), saved("tower", "10.0.0.2:47300", None)];
        assert!(matches!(find("Tower", &hosts, &[]), Err(LookupError::Ambiguous(..))));
    }

    #[test]
    fn an_announced_host_is_found_as_saved_when_it_is() {
        let hosts = [saved("Tower", "192.168.1.20:47300", Some("abc"))];
        let heard =
            [announced("DESKTOP-42", "192.168.1.30:47300", "abc"), announced("Lounge", "192.168.1.31:47300", "def")];
        assert_eq!(find("desktop-42", &hosts, &heard), Ok(FoundHost::Saved("192.168.1.20:47300".parse().unwrap())));
        assert_eq!(find("Lounge", &hosts, &heard), Ok(FoundHost::Announced(heard[1].clone())));
    }

    #[test]
    fn finds_a_display_by_number_name_or_id() {
        let displays = [display("\\\\?\\a", "Odyssey Ark"), display("\\\\?\\b", "")];
        assert_eq!(find_display("2", &displays), Some(&displays[1]));
        assert_eq!(find_display("odyssey ark", &displays), Some(&displays[0]));
        assert_eq!(find_display("\\\\?\\B", &displays), Some(&displays[1]));
        assert_eq!(find_display("0", &displays), None);
        assert_eq!(find_display("3", &displays), None);
    }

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
