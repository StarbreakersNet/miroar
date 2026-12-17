//! Control channel: one client at a time. Handshake, then stream start and stop.

use std::io;
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use miroar_protocol::capabilities::{decoder_limits, negotiate};
use miroar_protocol::control::{Channel, ChannelWriter, ClientMessage, ErrorKind, ServerMessage, StreamRequest};
use miroar_protocol::crypto::{Key, PacketCipher, SessionKeys};
use miroar_protocol::handshake::{self, Identity, PairingStore, ServerOutcome};
use miroar_protocol::now_us;
use miroar_protocol::pairing::PairingLimiter;
use miroar_protocol::video::{FormatLimit, VideoFormat};

use crate::config::ServerConfig;
use crate::media::{MediaBackend, MediaError};
use crate::store::ServerStore;
use crate::stream::{self, ErrorHandler, PacketSender, StatsHandler, Worker};

const BUSY_GRACE: Duration = Duration::from_secs(2);
/// Whole handshake, typing the pairing code included: an unauthenticated peer never holds a thread longer.
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(120);
/// Connections not yet authenticated; the others are dropped at once.
const MAX_HANDSHAKES: usize = 8;
/// The client pings every second: a longer silence means it is gone (sleep, network lost).
const SESSION_IDLE_TIMEOUT: Duration = Duration::from_secs(15);
/// A log page fits in one control message, even as JSON.
const LOG_PAGE_BYTES: usize = 24 * 1024;
const BUSY_POLL: Duration = Duration::from_millis(20);

/// Shows the pairing code to the host's user.
pub type PinDisplay = Arc<dyn Fn(&str) + Send + Sync>;

pub struct Server {
    config: ServerConfig,
    backend: Arc<dyn MediaBackend>,
    store: Arc<Mutex<ServerStore>>,
    show_pin: PinDisplay,
    is_busy: Arc<AtomicBool>,
    pairing: PairingLimiter,
    handshakes: AtomicUsize,
}

type Writer = Arc<Mutex<ChannelWriter<TcpStream>>>;

impl Server {
    pub fn new(config: ServerConfig, backend: Arc<dyn MediaBackend>, store: ServerStore, show_pin: PinDisplay) -> Self {
        Self {
            config,
            backend,
            store: Arc::new(Mutex::new(store)),
            show_pin,
            is_busy: Arc::new(AtomicBool::new(false)),
            pairing: PairingLimiter::default(),
            handshakes: AtomicUsize::new(0),
        }
    }

    /// Accepts clients until the listening socket fails.
    pub fn serve(self: Arc<Self>, listener: TcpListener) -> io::Result<()> {
        for stream in listener.incoming() {
            let stream = stream?;
            let server = self.clone();
            thread::spawn(move || server.handle(stream));
        }
        Ok(())
    }

    fn handle(&self, stream: TcpStream) {
        let peer = stream.peer_addr().ok();
        let Some(handshake) = HandshakeSlot::take(&self.handshakes) else {
            return log::warn!("Dropped connection from {peer:?}: too many handshakes in progress");
        };
        let (mut channel, ServerOutcome { client, keys }) = match self.authenticate(stream, peer) {
            Ok(authenticated) => authenticated,
            Err(error) => return log::info!("Handshake with {peer:?} failed: {error}"),
        };
        drop(handshake);
        if !self.take_slot() {
            let _ = channel.send(&ServerMessage::Error { kind: ErrorKind::Busy });
            return log::info!("Refused client {:?} from {peer:?}: another client is already watching", client.name);
        }
        log::info!("Client {:?} connected from {peer:?}", client.name);
        if let Err(error) = self.session(channel, &keys, peer) {
            log::info!("Session with {peer:?} ended: {error}");
        }
        self.is_busy.store(false, Ordering::Release);
    }

    /// Handshake under a deadline; then the client's silence ends the session.
    fn authenticate(
        &self,
        stream: TcpStream,
        peer: Option<SocketAddr>,
    ) -> Result<(Channel<TcpStream>, ServerOutcome), String> {
        let socket = stream.try_clone().map_err(|error| error.to_string())?;
        let watchdog = Watchdog::arm(socket.try_clone().map_err(|error| error.to_string())?, HANDSHAKE_TIMEOUT);
        let mut channel = Channel::from_tcp(stream).map_err(|error| error.to_string())?;
        let me = Identity { id: self.store().server_id().to_owned(), name: self.config.display_name() };
        let show_pin = self.show_pin.clone();
        let outcome =
            handshake::server_handshake(&mut channel, &me, &mut SharedStore(&self.store), &self.pairing, &mut |pin| {
                log::info!("Pairing requested from {peer:?}");
                show_pin(pin);
            });
        drop(watchdog);
        let outcome = outcome.map_err(|error| error.to_string())?;
        socket.set_read_timeout(Some(SESSION_IDLE_TIMEOUT)).map_err(|error| error.to_string())?;
        Ok((channel, outcome))
    }

    fn store(&self) -> std::sync::MutexGuard<'_, ServerStore> {
        self.store.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Reserves the host to install an update: no client is watching, and a client
    /// arriving during the installation is refused as if the host were busy.
    pub fn reserve_for_update(&self) -> bool {
        self.is_busy.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire).is_ok()
    }

    pub fn end_update_reservation(&self) {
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

    fn session(&self, channel: Channel<TcpStream>, keys: &SessionKeys, peer: Option<SocketAddr>) -> Result<(), String> {
        let (mut reader, writer) = channel.split();
        let writer: Writer = Arc::new(Mutex::new(writer));
        let cipher = PacketCipher::new(&keys.media);
        let keyframe_requested = Arc::new(AtomicBool::new(false));
        // Held until the session ends: dropping them stops the stream.
        let mut _workers: Vec<Worker> = Vec::new();
        let mut has_streamed = false;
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
                    let started = self.start_stream(&request, udp_peer, &cipher, &keyframe_requested, &writer);
                    match started {
                        Ok((reply, started_workers)) => {
                            _workers = started_workers;
                            send(&writer, &reply);
                        }
                        Err(error) => {
                            log::error!("Cannot start stream: {error}");
                            send(&writer, &ServerMessage::Error { kind: error_kind(&error) });
                        }
                    }
                }
                ClientMessage::RequestKeyframe => keyframe_requested.store(true, Ordering::Relaxed),
                ClientMessage::Ping { client_time_us } => {
                    send(&writer, &ServerMessage::Pong { client_time_us, server_time_us: now_us() });
                }
                ClientMessage::ReadLogs { query } => {
                    send(&writer, &ServerMessage::Logs { page: miroar_logging::read(&query, LOG_PAGE_BYTES) });
                }
                ClientMessage::Stop => return Ok(()),
                _ => return Err("unexpected message".to_owned()),
            }
        }
    }

    fn start_stream(
        &self,
        request: &StreamRequest,
        udp_peer: SocketAddr,
        cipher: &PacketCipher,
        keyframe_requested: &Arc<AtomicBool>,
        writer: &Writer,
    ) -> Result<(ServerMessage, Vec<Worker>), MediaError> {
        let negotiated = negotiate(&request.format, &request.capabilities);
        let mut wanted =
            VideoFormat { bitrate_kbps: negotiated.bitrate_kbps.min(self.config.max_bitrate_kbps), ..negotiated };
        if wanted.resolution.is_native() {
            wanted.resolution = request.capabilities.max_resolution;
        }
        let video = self.backend.open_video(&wanted, request.display.as_deref())?;
        let format = negotiate(&video.format(), &request.capabilities);
        let color = video.source_color();
        let display = video.display_id();
        let encoder = video.encoder();
        let mut limits = decoder_limits(&request.format, &negotiated);
        limits.extend(video.limits());
        log::info!("Streaming to {udp_peer}: {format:?}, display {color:?}");
        log_limits(&limits);
        let on_error = error_handler(writer.clone());
        let socket = || UdpSocket::bind(("0.0.0.0", 0)).map_err(|error| MediaError::Capture(error.to_string()));
        keyframe_requested.store(true, Ordering::Relaxed);
        let mut workers = stream::spawn_video(
            video,
            PacketSender::new(socket()?, udp_peer, cipher.clone()),
            request.parity_percent,
            keyframe_requested.clone(),
            on_error.clone(),
            stats_handler(writer.clone()),
        );
        let audio = if request.audio && self.config.audio {
            match self.backend.open_audio() {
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
            displays: self.backend.displays(),
            display,
            encoder,
            limits,
        };
        Ok((reply, workers))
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

fn stats_handler(writer: Writer) -> StatsHandler {
    Box::new(move |stats| send(&writer, &ServerMessage::HostStats(stats)))
}

fn error_handler(writer: Writer) -> ErrorHandler {
    Arc::new(move |error: MediaError| {
        log::error!("Stream interrupted: {error}");
        send(&writer, &ServerMessage::Error { kind: error_kind(&error) });
    })
}
