//! Announces the host on the local network (mDNS), so that clients list it without an address to type.

use std::time::Duration;

use mdns_sd::{IfKind, ServiceDaemon, ServiceInfo};
use miroar_protocol::PROTOCOL_VERSION;
use miroar_protocol::discovery::{self, KEY_ID, KEY_NAME, KEY_PROTOCOL, KEY_VERSION, SERVICE_TYPE};

/// Keep it for as long as the host should be visible; dropping it withdraws the announcement.
pub struct Announcement {
    daemon: ServiceDaemon,
}

/// Long enough for the goodbye to leave; a new announcement made sooner could reach clients first.
const WITHDRAW_TIMEOUT: Duration = Duration::from_secs(1);

impl Drop for Announcement {
    fn drop(&mut self) {
        if let Ok(done) = self.daemon.shutdown() {
            let _ = done.recv_timeout(WITHDRAW_TIMEOUT);
        }
    }
}

/// `None` when the network refuses: clients can still add the host by its address. With an
/// `interface`, only its addresses are announced, and only on it.
pub fn announce(name: &str, server_id: &str, port: u16, interface: Option<&str>) -> Option<Announcement> {
    let daemon =
        ServiceDaemon::new().inspect_err(|error| log::warn!("Automatic discovery unavailable: {error}")).ok()?;
    if let Some(interface) = interface {
        let limited = daemon
            .disable_interface(IfKind::All)
            .and_then(|()| daemon.enable_interface(IfKind::Name(interface.to_owned())));
        if let Err(error) = limited {
            log::warn!("Cannot limit the announcement to interface {interface:?}: {error}");
            let _ = daemon.shutdown();
            return None;
        }
    }
    let host_name = format!("{}.local.", discovery::dns_label(&computer_label(name), "miroar-host"));
    let properties = [
        (KEY_ID, server_id.to_owned()),
        (KEY_NAME, name.to_owned()),
        (KEY_PROTOCOL, PROTOCOL_VERSION.to_string()),
        (KEY_VERSION, env!("CARGO_PKG_VERSION").to_owned()),
    ];
    let instance = discovery::instance_name(name, server_id);
    let registered = ServiceInfo::new(SERVICE_TYPE, &instance, &host_name, "", port, &properties[..])
        .map(ServiceInfo::enable_addr_auto)
        .and_then(|info| daemon.register(info));
    match registered {
        Ok(()) => {
            log::info!("Announced on the local network as {instance:?}");
            Some(Announcement { daemon })
        }
        Err(error) => {
            log::warn!("Cannot announce the host on the local network: {error}");
            let _ = daemon.shutdown();
            None
        }
    }
}

fn computer_label(name: &str) -> String {
    std::env::var("COMPUTERNAME").ok().filter(|computer| !computer.is_empty()).unwrap_or_else(|| name.to_owned())
}
