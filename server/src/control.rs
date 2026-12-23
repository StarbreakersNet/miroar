//! Control channel: one client at a time. Handshake, then stream start and stop.

use std::io;
use std::net::{IpAddr, Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard, RwLock};
use std::thread;
use std::time::{Duration, Instant};

use miroar_protocol::capabilities::{decoder_limits, negotiate};
use miroar_protocol::control::{
    Channel, ChannelWriter, ClientMessage, ErrorKind, HostStats, HostUpdate, ServerMessage, StreamRequest,
};
use miroar_protocol::crop::CropRequest;
use miroar_protocol::crypto::{Key, PacketCipher, SessionKeys};
use miroar_protocol::handshake::{self, Identity, PairingStore, ServerOutcome};
use miroar_protocol::now_us;
use miroar_protocol::pairing::PairingLimiter;
use miroar_protocol::video::{FormatLimit, Resolution, VideoFormat};
use serde::Serialize;

use crate::config::ServerConfig;
use crate::media::{MediaBackend, MediaError};
use crate::network;
use crate::recovery::{self, RecoveryPlanner};
use crate::side_bars::CropWatch;
use crate::store::{PairedClient, ServerStore};
use crate::stream::{self, ErrorHandler, HiddenDesktop, PacketSender, StatsHandler, ViewRequests, Worker};

const BUSY_GRACE: Duration = Duration::from_secs(2);
/// Whole handshake, typing the pairing code included: an unauthenticated peer never holds a thread longer.
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(120);
/// Connections not yet authenticated; the others are dropped at once.
const MAX_HANDSHAKES: usize = 8;
/// The client pings several times per second: a longer silence means it is gone (sleep, network lost).
const SESSION_IDLE_TIMEOUT: Duration = Duration::from_secs(15);
/// A log page fits in one control message, even as JSON.
const LOG_PAGE_BYTES: usize = 24 * 1024;
const BUSY_POLL: Duration = Duration::from_millis(20);

/// What the host's user sees: the pairing code, who is watching, the host statistics.
/// Called from the session threads.
pub trait HostEvents: Send + Sync {
    fn pin_shown(&self, pin: &str);

    /// The code shown by `pin_shown` is no longer expected, whether pairing succeeded or not.
    fn pairing_ended(&self) {}

    /// Who is watching (`Server::active_session`) or whether the host listens changed.
    fn status_changed(&self) {}

    fn host_stats(&self, _stats: &HostStats) {}
}

/// The host's own updates, which the watching client follows and can start.
pub trait HostUpdates: Send + Sync {
    fn state(&self) -> HostUpdate;

    /// In the background: the new state reaches the client through `state`.
    fn check(&self);

    /// Installs the ready version while the client still watches, then restarts the host.
    fn install(&self) -> Result<(), String>;

    /// Moves to the client's update channel and looks for its version, in the background.
    fn follow_channel(&self, channel: &str) -> Result<(), String>;
}

/// A closure only shows the pairing code (console server, tests).
impl<F: Fn(&str) + Send + Sync> HostEvents for F {
    fn pin_shown(&self, pin: &str) {
        self(pin);
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActiveSession {
    pub client_name: String,
    pub address: Option<SocketAddr>,
    /// `None` until the client starts the stream.
    pub format: Option<VideoFormat>,
    pub has_audio: bool,
}

pub struct Server {
    config: RwLock<ServerConfig>,
    backend: RwLock<Arc<dyn MediaBackend>>,
    store: Arc<Mutex<ServerStore>>,
    events: Arc<dyn HostEvents>,
    is_busy: Arc<AtomicBool>,
    pairing: PairingLimiter,
    handshakes: AtomicUsize,
    session: Mutex<Option<ActiveSession>>,
    connection: Mutex<Option<Connection>>,
    updates: RwLock<Option<Arc<dyn HostUpdates>>>,
}

/// The watching client's connection, closed if the host's user forgets this client.
struct Connection {
    client_id: String,
    socket: TcpStream,
}

type Writer = Arc<Mutex<ChannelWriter<TcpStream>>>;

impl Server {
    pub fn new(
        config: ServerConfig,
        backend: Arc<dyn MediaBackend>,
        store: ServerStore,
        events: Arc<dyn HostEvents>,
    ) -> Self {
        Self {
            config: RwLock::new(config),
            backend: RwLock::new(backend),
            store: Arc::new(Mutex::new(store)),
            events,
            is_busy: Arc::new(AtomicBool::new(false)),
            pairing: PairingLimiter::default(),
            handshakes: AtomicUsize::new(0),
            session: Mutex::new(None),
            connection: Mutex::new(None),
            updates: RwLock::new(None),
        }
    }

    /// Without it (console server, tests), clients see no host update.
    pub fn set_updates(&self, updates: Arc<dyn HostUpdates>) {
        *self.updates.write().unwrap_or_else(|e| e.into_inner()) = Some(updates);
    }

    fn updates(&self) -> Option<Arc<dyn HostUpdates>> {
        self.updates.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Accepts clients until the listening socket fails.
    pub fn serve(self: Arc<Self>, listener: TcpListener) -> io::Result<()> {
        self.serve_until(listener, &AtomicBool::new(false))
    }

    /// Like `serve`, until `stop` is set: the next connection then ends the loop
    /// unanswered, which is how a waiting `accept` is woken up.
    pub fn serve_until(self: Arc<Self>, listener: TcpListener, stop: &AtomicBool) -> io::Result<()> {
        for stream in listener.incoming() {
            if stop.load(Ordering::Acquire) {
                break;
            }
            let stream = match stream {
                Ok(stream) => stream,
                Err(error) if is_lost_connection(&error) => {
                    log::warn!("A connection was lost before it was accepted: {error}");
                    continue;
                }
                Err(error) => return Err(error),
            };
            let server = self.clone();
            thread::spawn(move || server.handle(stream));
        }
        Ok(())
    }

    pub fn config(&self) -> ServerConfig {
        self.config.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Takes effect from the next session (name) or the next stream (display, bitrate cap, audio).
    pub fn set_config(&self, config: ServerConfig, backend: Option<Arc<dyn MediaBackend>>) {
        *self.config.write().unwrap_or_else(|e| e.into_inner()) = config;
        if let Some(backend) = backend {
            *self.backend.write().unwrap_or_else(|e| e.into_inner()) = backend;
        }
    }

    pub fn backend(&self) -> Arc<dyn MediaBackend> {
        self.backend.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn active_session(&self) -> Option<ActiveSession> {
        self.session().clone()
    }

    pub fn server_id(&self) -> String {
        self.store().server_id().to_owned()
    }

    pub fn paired_clients(&self) -> Vec<PairedClient> {
        self.store().clients().to_vec()
    }

    /// The client will have to pair again; a session it has open ends.
    pub fn forget_client(&self, id: &str) {
        self.store().remove(id);
        if let Some(connection) = self.connection().as_ref().filter(|connection| connection.client_id == id) {
            log::info!("The watching client was forgotten: closing its session");
            let _ = connection.socket.shutdown(Shutdown::Both);
        }
    }

    fn connection(&self) -> MutexGuard<'_, Option<Connection>> {
        self.connection.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn is_paired(&self, id: &str) -> bool {
        self.store().secret(id).is_some()
    }

    fn session(&self) -> MutexGuard<'_, Option<ActiveSession>> {
        self.session.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn set_session(&self, session: Option<ActiveSession>) {
        *self.session() = session;
        self.events.status_changed();
    }

    fn update_session(&self, update: impl FnOnce(&mut ActiveSession)) {
        if let Some(session) = self.session().as_mut() {
            update(session);
        }
        self.events.status_changed();
    }

    fn handle(&self, stream: TcpStream) {
        let peer = stream.peer_addr().ok();
        let local = stream.local_addr().map_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED), |local| local.ip());
        if let Some(interface) = self.config().interface.filter(|interface| !is_through(interface, local)) {
            return log::warn!("Dropped connection from {peer:?}: it did not come through interface {interface:?}");
        }
        let Some(handshake) = HandshakeSlot::take(&self.handshakes) else {
            return log::warn!("Dropped connection from {peer:?}: too many handshakes in progress");
        };
        let (mut channel, socket, outcome) = match self.authenticate(stream, peer) {
            Ok(authenticated) => authenticated,
            Err(error) => return log::info!("Handshake with {peer:?} failed: {error}"),
        };
        let ServerOutcome { client, keys, can_follow_host_update } = outcome;
        drop(handshake);
        self.store().update_name(&client);
        if !self.take_slot() {
            let _ = channel.send(&ServerMessage::error(ErrorKind::Busy));
            return log::info!("Refused client {:?} from {peer:?}: another client is already watching", client.name);
        }
        log::info!("Client {:?} connected from {peer:?}", client.name);
        self.set_session(Some(ActiveSession {
            client_name: client.name.clone(),
            address: peer,
            format: None,
            has_audio: false,
        }));
        let updates = self.updates().filter(|_| can_follow_host_update);
        let context = SessionContext { client_name: &client.name, peer, local, updates };
        *self.connection() = Some(Connection { client_id: client.id.clone(), socket });
        // Forgotten since its handshake: `forget_client` had no connection to close yet.
        let result = if self.is_paired(&client.id) {
            self.run_session(channel, &keys, &context)
        } else {
            Err("client no longer paired".to_owned())
        };
        if let Err(error) = result {
            log::info!("Session with {peer:?} ended: {error}");
        }
        *self.connection() = None;
        self.set_session(None);
        self.is_busy.store(false, Ordering::Release);
    }

    /// Handshake under a deadline; then the client's silence ends the session.
    fn authenticate(
        &self,
        stream: TcpStream,
        peer: Option<SocketAddr>,
    ) -> Result<(Channel<TcpStream>, TcpStream, ServerOutcome), String> {
        let socket = stream.try_clone().map_err(|error| error.to_string())?;
        let watchdog = Watchdog::arm(socket.try_clone().map_err(|error| error.to_string())?, HANDSHAKE_TIMEOUT);
        let mut channel = Channel::from_tcp(stream).map_err(|error| error.to_string())?;
        let me = Identity { id: self.store().server_id().to_owned(), name: self.config().display_name() };
        let events = self.events.clone();
        let mut is_pin_shown = false;
        let outcome =
            handshake::server_handshake(&mut channel, &me, &mut SharedStore(&self.store), &self.pairing, &mut |pin| {
                log::info!("Pairing requested from {peer:?}");
                is_pin_shown = true;
                events.pin_shown(pin);
            });
        drop(watchdog);
        if is_pin_shown {
            self.events.pairing_ended();
        }
        let outcome = outcome.map_err(|error| error.to_string())?;
        socket.set_read_timeout(Some(SESSION_IDLE_TIMEOUT)).map_err(|error| error.to_string())?;
        Ok((channel, socket, outcome))
    }

    fn store(&self) -> std::sync::MutexGuard<'_, ServerStore> {
        self.store.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Reserves the host while it installs an update or runs a check: no client is
    /// watching, and a client arriving meanwhile is refused as if the host were busy.
    pub fn reserve(&self) -> bool {
        self.is_busy.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire).is_ok()
    }

    pub fn end_reservation(&self) {
        self.is_busy.store(false, Ordering::Release);
    }

    /// The previous client may still be leaving (reconnection right after a stop):
    /// its slot frees up once its capture threads have finished, so it gets this delay.
    fn take_slot(&self) -> bool {
        let deadline = Instant::now() + BUSY_GRACE;
        loop {
            if !self.is_busy.swap(true, Ordering::AcqRel) {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            thread::sleep(BUSY_POLL);
        }
    }

    fn run_session(
        &self,
        channel: Channel<TcpStream>,
        keys: &SessionKeys,
        context: &SessionContext,
    ) -> Result<(), String> {
        let (peer, local) = (context.peer, context.local);
        let (mut reader, writer) = channel.split();
        let writer: Writer = Arc::new(Mutex::new(writer));
        let cipher = PacketCipher::new(&keys.media);
        let planner = Arc::new(Mutex::new(RecoveryPlanner::default()));
        // Held until the session ends: dropping them stops the stream.
        let mut _workers: Vec<Worker> = Vec::new();
        let mut has_streamed = false;
        let mut crop: Option<Arc<CropWatch>> = None;
        let hidden_desktop = HiddenDesktop::default();
        let mut update_relay = UpdateRelay::default();
        loop {
            match reader.recv::<ClientMessage>().map_err(|error| error.to_string())? {
                ClientMessage::StartStream { request } => {
                    // Datagram nonces restart with each stream and the media key lasts the session:
                    // a second stream would reuse them.
                    if std::mem::replace(&mut has_streamed, true) {
                        return Err("second stream requested in the same session".to_owned());
                    }
                    let peer_ip = peer.ok_or("unknown client address")?.ip();
                    let udp_peer = SocketAddr::new(peer_ip, request.udp_port);
                    hidden_desktop.set(request.hides_desktop == Some(true), request.desktop_tuning);
                    let hidden = hidden_desktop.clone();
                    let started = self.start_stream(&request, (local, udp_peer), &cipher, &planner, hidden, &writer);
                    match started {
                        Ok(StartedStream { reply, workers, crop: started_crop }) => {
                            _workers = workers;
                            crop = started_crop;
                            if let ServerMessage::StreamStarted { format, audio, .. } = &reply {
                                self.update_session(|session| {
                                    session.format = Some(*format);
                                    session.has_audio = audio.is_some();
                                });
                            }
                            send(&writer, &reply);
                            update_relay.relay(context, &writer);
                        }
                        Err(error) => {
                            log::error!("Cannot start stream: {error}");
                            send(&writer, &ServerMessage::error(error_kind(&error)));
                        }
                    }
                }
                ClientMessage::RequestKeyframe => recovery::lock(&planner).request_keyframe(),
                ClientMessage::FramesLost { first, last } => recovery::lock(&planner).report_lost(first, last),
                ClientMessage::Ping { client_time_us } => {
                    send(&writer, &ServerMessage::Pong { client_time_us, server_time_us: now_us() });
                    if has_streamed {
                        update_relay.relay(context, &writer);
                    }
                }
                ClientMessage::ReadLogs { query } => {
                    send(&writer, &ServerMessage::Logs { page: miroar_logging::read(&query, LOG_PAGE_BYTES) });
                }
                ClientMessage::CheckHostUpdate => {
                    if let Some(updates) = &context.updates {
                        updates.check();
                    }
                }
                ClientMessage::InstallHostUpdate => {
                    install_for_client(context);
                    update_relay.relay(context, &writer);
                }
                ClientMessage::FollowChannel { channel } => {
                    follow_channel(context, &channel);
                    update_relay.relay(context, &writer);
                }
                ClientMessage::Crop { request } => {
                    if let Some(crop) = &crop {
                        crop.request(request);
                    }
                }
                ClientMessage::HideDesktop { is_hidden, tuning } => hidden_desktop.set(is_hidden, tuning),
                ClientMessage::Stop => return Ok(()),
                ClientMessage::Unknown => log::debug!("Ignored a message of a newer client"),
                _ => return Err("unexpected message".to_owned()),
            }
        }
    }

    fn start_stream(
        &self,
        request: &StreamRequest,
        (source, udp_peer): (IpAddr, SocketAddr),
        cipher: &PacketCipher,
        planner: &Arc<Mutex<RecoveryPlanner>>,
        hidden_desktop: HiddenDesktop,
        writer: &Writer,
    ) -> Result<StartedStream, MediaError> {
        let config = self.config();
        let backend = self.backend();
        let negotiated = negotiate(&request.format, &request.capabilities);
        let mut wanted =
            VideoFormat { bitrate_kbps: negotiated.bitrate_kbps.min(config.max_bitrate_kbps), ..negotiated };
        if wanted.resolution.is_native() {
            wanted.resolution = request.capabilities.max_resolution;
        }
        let video = backend.open_video(&wanted, request.display.as_deref())?;
        let format = negotiate(&video.format(), &request.capabilities);
        let color = video.source_color();
        let display = video.display_id();
        let encoder = video.encoder();
        let mut limits = decoder_limits(&request.format, &negotiated);
        limits.extend(video.limits());
        log::info!("Streaming to {udp_peer}: {format:?}, display {color:?}");
        log_limits(&limits);
        let on_error = error_handler(writer.clone());
        // Sent from the address the client reached: the stream leaves through the interface it came in by.
        let socket = || UdpSocket::bind((source, 0)).map_err(|error| MediaError::Capture(error.to_string()));
        recovery::lock(planner).request_keyframe();
        let can_invalidate_frames = video.can_invalidate_frames();
        let can_crop = video.can_scan_sides();
        let can_hide_desktop = video.can_hide_desktop();
        let crop = request.crop.filter(|_| can_crop).map(|crop| crop_watch(format.resolution, crop, writer.clone()));
        let mut workers = stream::spawn_video(
            video,
            PacketSender::new(socket()?, udp_peer, cipher.clone()),
            request.parity_percent,
            planner.clone(),
            ViewRequests { crop: crop.clone(), hidden_desktop },
            on_error.clone(),
            stats_handler(writer.clone(), self.events.clone()),
        );
        workers.push(stream::spawn_network_report(udp_peer));
        let audio = if request.audio && config.audio {
            match backend.open_audio() {
                Ok(audio) => {
                    let audio_format = audio.format();
                    let sender = PacketSender::new(socket()?, udp_peer, cipher.clone());
                    workers.push(stream::spawn_audio(audio, sender, on_error));
                    Some(audio_format)
                }
                Err(error) => {
                    log::warn!("Streaming without audio: {error}");
                    None
                }
            }
        } else {
            None
        };
        let reply = ServerMessage::StreamStarted {
            format,
            parity_percent: request.parity_percent,
            audio,
            color,
            displays: backend.displays(),
            display,
            encoder,
            limits,
            can_invalidate_frames,
            can_crop,
            can_hide_desktop,
        };
        Ok(StartedStream { reply, workers, crop })
    }
}

struct StartedStream {
    reply: ServerMessage,
    workers: Vec<Worker>,
    /// `None` when the client or the host cannot hide the side bars.
    crop: Option<Arc<CropWatch>>,
}

struct SessionContext<'a> {
    client_name: &'a str,
    peer: Option<SocketAddr>,
    local: IpAddr,
    /// Only for a client that follows them.
    updates: Option<Arc<dyn HostUpdates>>,
}

/// Sends the host's update state to the client when it changed since the last one sent.
#[derive(Default)]
struct UpdateRelay {
    sent: Option<HostUpdate>,
}

impl UpdateRelay {
    fn relay(&mut self, context: &SessionContext, writer: &Writer) {
        let Some(updates) = &context.updates else {
            return;
        };
        let update = updates.state();
        if self.sent.as_ref() != Some(&update) {
            send(writer, &ServerMessage::HostUpdate { update: update.clone() });
            self.sent = Some(update);
        }
    }
}

fn install_for_client(context: &SessionContext) {
    let Some(updates) = &context.updates else {
        return log::warn!("Client {:?} asked for a host update, which this host cannot install", context.client_name);
    };
    log::info!("Client {:?} asked to install the host update", context.client_name);
    if let Err(error) = updates.install() {
        log::error!("Cannot install the host update asked by the client: {error}");
    }
}

fn follow_channel(context: &SessionContext, channel: &str) {
    log::info!("Client {:?} asked the host to follow the {channel:?} update channel", context.client_name);
    if let Some(updates) = &context.updates
        && let Err(error) = updates.follow_channel(channel)
    {
        log::error!("Cannot follow the {channel:?} update channel: {error}");
    }
}

pub fn log_limits(limits: &[FormatLimit]) {
    for limit in limits {
        log::warn!("Format lowered: {}", limit.describe());
    }
}

/// A connection still in its handshake; `None` past [`MAX_HANDSHAKES`].
struct HandshakeSlot<'a>(&'a AtomicUsize);

impl<'a> HandshakeSlot<'a> {
    fn take(count: &'a AtomicUsize) -> Option<Self> {
        let previous = count.fetch_add(1, Ordering::AcqRel);
        let slot = Self(count);
        (previous < MAX_HANDSHAKES).then_some(slot)
    }
}

impl Drop for HandshakeSlot<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Closes the connection if it is not dropped within `limit`: a read timeout alone
/// would let a peer that sends a byte now and then hold the handshake forever.
struct Watchdog {
    _disarm: mpsc::Sender<()>,
}

impl Watchdog {
    fn arm(socket: TcpStream, limit: Duration) -> Self {
        let (disarm, disarmed) = mpsc::channel::<()>();
        thread::spawn(move || {
            if disarmed.recv_timeout(limit) == Err(RecvTimeoutError::Timeout) {
                let _ = socket.shutdown(Shutdown::Both);
            }
        });
        Self { _disarm: disarm }
    }
}

/// Locks the store for each read or write only: a slow handshake must not block the others.
struct SharedStore<'a>(&'a Mutex<ServerStore>);

impl PairingStore for SharedStore<'_> {
    fn secret(&self, client_id: &str) -> Option<Key> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).secret(client_id)
    }

    fn save(&mut self, client: &Identity, secret: Key) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).save(client, secret);
    }
}

fn send(writer: &Writer, message: &ServerMessage) {
    if let Err(error) = writer.lock().unwrap_or_else(|e| e.into_inner()).send(message) {
        log::warn!("Cannot send to client: {error}");
    }
}

fn error_kind(error: &MediaError) -> ErrorKind {
    match error {
        MediaError::Encoder(_) => ErrorKind::EncoderFailed,
        MediaError::Capture(_) | MediaError::Audio(_) => ErrorKind::CaptureFailed,
    }
}

fn stats_handler(writer: Writer, events: Arc<dyn HostEvents>) -> StatsHandler {
    Box::new(move |stats| {
        events.host_stats(&stats);
        send(&writer, &ServerMessage::HostStats(stats));
    })
}

fn crop_watch(size: Resolution, request: CropRequest, writer: Writer) -> Arc<CropWatch> {
    let on_change = Box::new(move |crop| send(&writer, &ServerMessage::Crop { crop }));
    Arc::new(CropWatch::new(size, request, on_change))
}

fn error_handler(writer: Writer) -> ErrorHandler {
    Arc::new(move |error: MediaError| {
        log::error!("Stream interrupted: {error}");
        send(&writer, &ServerMessage::error(error_kind(&error)));
    })
}

/// The peer left before `accept`, which Windows reports as an error of `accept` itself: the
/// listening socket is still good.
fn is_lost_connection(error: &io::Error) -> bool {
    matches!(error.kind(), io::ErrorKind::ConnectionReset | io::ErrorKind::ConnectionAborted)
}

/// Loopback stays open, for a client on the host itself.
fn is_through(interface: &str, local: IpAddr) -> bool {
    local.is_loopback() || network::addresses_of(interface).contains(&local)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_chosen_interface_lets_clients_in() {
        assert!(!is_through("no-such-interface", IpAddr::V4(Ipv4Addr::new(192, 168, 1, 20))));
        assert!(is_through("no-such-interface", IpAddr::V4(Ipv4Addr::LOCALHOST)));
    }

    #[test]
    fn a_peer_gone_before_accept_does_not_stop_listening() {
        assert!(is_lost_connection(&io::ErrorKind::ConnectionReset.into()));
        assert!(is_lost_connection(&io::ErrorKind::ConnectionAborted.into()));
        assert!(!is_lost_connection(&io::ErrorKind::InvalidInput.into()));
    }
}
