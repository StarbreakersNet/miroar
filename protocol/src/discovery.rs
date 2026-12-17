//! Automatic discovery on the local network (mDNS / DNS-SD): the host announces itself, the client
//! lists the hosts it hears without an address to type. Only what both sides agree on is here; the
//! network side is in the server and the client core. Pairing still authenticates the host.
//!
//! Multicast does not cross routers or most VPNs: a remote host is added by its address.

pub const SERVICE_TYPE: &str = "_miroar._tcp.local.";

/// Keys of the TXT record.
pub const KEY_ID: &str = "id";
pub const KEY_NAME: &str = "name";
pub const KEY_PROTOCOL: &str = "protocol";
pub const KEY_VERSION: &str = "version";

const MAX_LABEL: usize = 63;
const SERVER_ID_SUFFIX: usize = 8;

/// A DNS label (letters, digits and dashes) built from a free-form name.
pub fn dns_label(name: &str, fallback: &str) -> String {
    let label: String =
        name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '-' }).take(MAX_LABEL).collect();
    let label = label.trim_matches('-');
    if label.is_empty() { fallback.to_owned() } else { label.to_owned() }
}

/// Instance name of a host: two hosts with the same name stay distinct.
pub fn instance_name(name: &str, server_id: &str) -> String {
    let suffix: String = server_id.chars().take(SERVER_ID_SUFFIX).collect();
    let base: String = dns_label(name, "miroar").chars().take(MAX_LABEL - SERVER_ID_SUFFIX - 1).collect();
    format!("{base}-{suffix}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_are_dns_safe() {
        assert_eq!(dns_label("Bureau d'été", "x"), "Bureau-d--t");
        assert_eq!(dns_label("GAMING-HOST", "x"), "GAMING-HOST");
        assert_eq!(dns_label("  ", "x"), "x");
        assert_eq!(dns_label(&"a".repeat(100), "x").len(), 63);
    }

    #[test]
    fn instance_names_carry_the_server_id() {
        assert_eq!(instance_name("Gaming host", "0123456789abcdef"), "Gaming-host-01234567");
        assert!(instance_name(&"a".repeat(100), "0123456789abcdef").len() <= 63);
    }
}
