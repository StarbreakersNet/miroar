//! The host as a long-running service, driven by the app: it listens for clients, takes
//! new settings while running and reports its state.

use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::check::{self, CheckReport};
use crate::config::ServerConfig;
use crate::control::{ActiveSession, HostEvents, Server};
use crate::discovery::{self, Announcement};
use crate::media::backend_for;
use crate::network;
use crate::store::ServerStore;

/// After an update, the previous process may hold the port for a few more moments.
const BIND_PATIENCE: Duration = Duration::from_secs(15);
const BIND_RETRY: Duration = Duration::from_millis(500);
const WAKE_TIMEOUT: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HostStatus {
    pub name: String,
    pub port: u16,
    /// What to type on a client of the local network.
    pub local_address: Option<IpAddr>,
    /// The interface chosen in the settings is gone (cable unplugged, VPN off): no client can connect.
    pub is_interface_missing: bool,
    /// Connected networks where Windows' firewall drops clients unless Miroar was allowed there.
    pub public_networks: Vec<String>,
    pub is_listening: bool,
    /// Why the host does not listen, in English (port taken…).
    pub listen_error: Option<String>,
    pub session: Option<ActiveSession>,
    pub paired_clients: Vec<ClientSummary>,
    pub is_test_pattern: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientSummary {
    pub id: String,
    pub name: String,
}

#[derive(Default)]
struct Listening {
    port: u16,
    /// Stops the current accept loop; a loop whose flag is no longer this one is stale.
    stop: Option<Arc<AtomicBool>>,
    is_listening: bool,
    error: Option<String>,
}

pub struct HostService {
    server: Arc<Server>,
    config_path: Option<PathBuf>,
    events: Arc<dyn HostEvents>,
    listening: Mutex<Listening>,
    announcement: Mutex<Option<Announcement>>,
}

impl HostService {
    /// `config_path`: where `apply_settings` saves; `None` keeps them in memory (tests).
    pub fn start(
        config: ServerConfig,
        config_path: Option<PathBuf>,
        store: ServerStore,
        events: Arc<dyn HostEvents>,
    ) -> Result<Arc<Self>, String> {
        let backend = backend_for(&config)?;
        let port = config.port;
        let server = Arc::new(Server::new(config, backend, store, events.clone()));
        let service = Arc::new(Self {
            server,
            config_path,
            events,
            listening: Mutex::new(Listening::default()),
            announcement: Mutex::new(None),
        });
        service.listen(port);
        service.announce();
        Ok(service)
    }

    pub fn server(&self) -> &Arc<Server> {
        &self.server
    }

    pub fn settings(&self) -> ServerConfig {
        self.server.config()
    }

    pub fn status(&self) -> HostStatus {
        let config = self.server.config();
        let interface_addresses = config.interface.as_deref().map(network::addresses_of);
        let listening = self.listening();
        HostStatus {
            name: config.display_name(),
            port: listening.port,
            local_address: match &interface_addresses {
                Some(addresses) => addresses.first().copied(),
                None => local_address(),
            },
            is_interface_missing: interface_addresses.is_some_and(|addresses| addresses.is_empty()),
            public_networks: network::public_networks(),
            is_listening: listening.is_listening,
            listen_error: listening.error.clone(),
            session: self.server.active_session(),
            paired_clients: self
                .server
                .paired_clients()
                .into_iter()
                .map(|client| ClientSummary { id: client.id, name: client.name })
                .collect(),
            is_test_pattern: config.test_pattern,
        }
    }

    /// Saved, then applied: the port at once, the rest from the next session or stream.
    pub fn apply_settings(self: &Arc<Self>, settings: ServerConfig) -> Result<(), String> {
        if settings.port == 0 {
            return Err("port 0 is not allowed".to_owned());
        }
        let old = self.server.config();
        if settings == old {
            return Ok(());
        }
        let is_new_source = settings.display != old.display || settings.test_pattern != old.test_pattern;
        let backend = if is_new_source { Some(backend_for(&settings)?) } else { None };
        if let Some(path) = &self.config_path {
            settings.save(path)?;
        }
        log::info!("Host settings changed: {settings:?}");
        let port = settings.port;
        let new = settings.clone();
        self.server.set_config(settings, backend);
        if port != old.port {
            self.stop_listening();
            self.listen(port);
        }
        if (new.announce, new.display_name(), new.port, &new.interface)
            != (old.announce, old.display_name(), old.port, &old.interface)
        {
            self.announce();
        }
        self.events.status_changed();
        Ok(())
    }

    /// Listens again on the port from the settings, after a failure (port taken by another program).
    pub fn retry_listening(self: &Arc<Self>) {
        self.stop_listening();
        self.listen(self.server.config().port);
    }

    pub fn forget_client(&self, id: &str) {
        self.server.forget_client(id);
        self.events.status_changed();
    }

    /// `None` while a client is watching: the check would compete with its stream for the encoder.
    pub fn check(&self) -> Option<CheckReport> {
        if !self.server.reserve() {
            return None;
        }
        let report = check::run(self.server.backend().as_ref());
        self.server.end_reservation();
        Some(report)
    }

    /// Replaces the announcement on the local network, so that it carries the current name and port.
    fn announce(&self) {
        let mut announcement = self.announcement.lock().unwrap_or_else(|e| e.into_inner());
        *announcement = None;
        let config = self.server.config();
        if config.announce {
            *announcement = discovery::announce(
                &config.display_name(),
                &self.server.server_id(),
                config.port,
                config.interface.as_deref(),
            );
        }
    }

    fn listening(&self) -> MutexGuard<'_, Listening> {
        self.listening.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn listen(self: &Arc<Self>, port: u16) {
        let stop = Arc::new(AtomicBool::new(false));
        *self.listening() = Listening { port, stop: Some(stop.clone()), is_listening: false, error: None };
        let service = self.clone();
        let spawned = thread::Builder::new().name("miroar-listen".into()).spawn(move || service.accept(port, stop));
        if let Err(error) = spawned {
            self.listening().error = Some(error.to_string());
        }
        self.events.status_changed();
    }

    fn accept(&self, port: u16, stop: Arc<AtomicBool>) {
        let listener = match bind(port, &stop) {
            Ok(listener) => listener,
            Err(error) => {
                log::error!("Cannot listen on port {port}: {error}");
                return self.set_listening(&stop, Err(error));
            }
        };
        log::info!("Listening on port {port}");
        self.set_listening(&stop, Ok(()));
        let result = self.server.clone().serve_until(listener, &stop);
        if !stop.load(Ordering::Acquire) {
            let error = result.err().map_or_else(|| "stopped".to_owned(), |error| error.to_string());
            log::error!("Stopped listening on port {port}: {error}");
            self.set_listening(&stop, Err(error));
        }
    }

    fn set_listening(&self, stop: &Arc<AtomicBool>, result: Result<(), String>) {
        {
            let mut listening = self.listening();
            if !listening.stop.as_ref().is_some_and(|current| Arc::ptr_eq(current, stop)) {
                return;
            }
            listening.is_listening = result.is_ok();
            listening.error = result.err();
        }
        self.events.status_changed();
    }

    fn stop_listening(&self) {
        let (port, stop) = {
            let mut listening = self.listening();
            listening.is_listening = false;
            (listening.port, listening.stop.take())
        };
        if let Some(stop) = stop {
            stop.store(true, Ordering::Release);
            let local = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
            let _ = TcpStream::connect_timeout(&local, WAKE_TIMEOUT);
        }
    }
}

/// The address of the interface the system would use towards the internet: connecting a UDP
/// socket sends nothing.
fn local_address() -> Option<IpAddr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect((Ipv4Addr::new(8, 8, 8, 8), 53)).ok()?;
    Some(socket.local_addr().ok()?.ip()).filter(|ip| !ip.is_unspecified())
}

fn bind(port: u16, stop: &AtomicBool) -> Result<TcpListener, String> {
    let deadline = Instant::now() + BIND_PATIENCE;
    loop {
        match TcpListener::bind((Ipv4Addr::UNSPECIFIED, port)) {
            Ok(listener) => return Ok(listener),
            Err(error)
                if error.kind() == std::io::ErrorKind::AddrInUse
                    && Instant::now() < deadline
                    && !stop.load(Ordering::Acquire) =>
            {
                thread::sleep(BIND_RETRY);
            }
            Err(error) => return Err(format!("port {port}: {error}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Counter(std::sync::atomic::AtomicUsize);

    impl HostEvents for Counter {
        fn pin_shown(&self, _pin: &str) {}

        fn status_changed(&self) {
            self.0.fetch_add(1, Ordering::Relaxed);
        }
    }

    fn free_port() -> u16 {
        TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap().local_addr().unwrap().port()
    }

    fn wait_for(service: &HostService, condition: impl Fn(&HostStatus) -> bool) -> HostStatus {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let status = service.status();
            if condition(&status) || Instant::now() > deadline {
                return status;
            }
            thread::sleep(Duration::from_millis(20));
        }
    }

    fn start(port: u16) -> Arc<HostService> {
        let config = ServerConfig { port, test_pattern: true, announce: false, ..ServerConfig::default() };
        let events = Arc::new(Counter(Default::default()));
        HostService::start(config, None, ServerStore::open(None), events).unwrap()
    }

    #[test]
    fn moves_to_a_new_port() {
        let (first, second) = (free_port(), free_port());
        let service = start(first);
        assert!(wait_for(&service, |status| status.is_listening).is_listening);
        let settings = ServerConfig { port: second, ..service.settings() };
        service.apply_settings(settings).unwrap();
        let status = wait_for(&service, |status| status.is_listening);
        assert_eq!((status.port, status.is_listening), (second, true));
        assert!(TcpStream::connect((Ipv4Addr::LOCALHOST, second)).is_ok());
    }

    #[test]
    fn rejects_port_zero() {
        let service = start(free_port());
        assert!(service.apply_settings(ServerConfig { port: 0, ..service.settings() }).is_err());
    }

    #[test]
    fn check_needs_a_free_host() {
        let service = start(free_port());
        assert!(service.server().reserve());
        assert_eq!(service.check(), None);
        service.server().end_reservation();
        assert!(service.check().is_some_and(|report| report.video.is_ok));
    }
}
