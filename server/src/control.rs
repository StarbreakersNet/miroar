//! Control channel: one client at a time. Handshake, then stream start and stop.

use std::io;
use std::net::{SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use miroar_protocol::capabilities::{decoder_limits, negotiate};
use miroar_protocol::control::{Channel, ChannelWriter, ClientMessage, ErrorKind, ServerMessage, StreamRequest};
use miroar_protocol::crypto::PacketCipher;
use miroar_protocol::handshake::{self, Identity};
use miroar_protocol::now_us;
use miroar_protocol::video::{FormatLimit, VideoFormat};

use crate::config::ServerConfig;
use crate::media::{MediaBackend, MediaError};
use crate::store::ServerStore;
use crate::stream::{self, ErrorHandler, PacketSender, StatsHandler, Worker};

const BUSY_GRACE: Duration = Duration::from_secs(2);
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
        let mut channel = match Channel::from_tcp(stream) {
            Ok(channel) => channel,
            Err(error) => return log::warn!("Connection from {peer:?} failed: {error}"),
        };
        if !self.take_slot() {
            let _ = channel.recv::<ClientMessage>();
            let _ = channel.send(&ServerMessage::Error { kind: ErrorKind::Busy });
            return log::info!("Refused client {peer:?}: another client is already watching");
        }
        if let Err(error) = self.session(channel, peer) {
            log::info!("Session with {peer:?} ended: {error}");
        }
        self.is_busy.store(false, Ordering::Release);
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

    fn session(&self, mut channel: Channel<TcpStream>, peer: Option<SocketAddr>) -> Result<(), String> {
        let me = Identity {
            id: self.store.lock().unwrap_or_else(|e| e.into_inner()).server_id().to_owned(),
            name: self.config.display_name(),
        };
        let outcome = {
            let mut store = self.store.lock().unwrap_or_else(|e| e.into_inner());
            let show_pin = self.show_pin.clone();
            handshake::server_handshake(&mut channel, &me, &mut *store, &mut |pin| show_pin(pin))
                .map_err(|error| error.to_string())?
        };
        log::info!("Client {:?} connected from {peer:?}", outcome.client.name);
        let (mut reader, writer) = channel.split();
        let writer: Writer = Arc::new(Mutex::new(writer));
        let cipher = PacketCipher::new(&outcome.keys.media);
        let keyframe_requested = Arc::new(AtomicBool::new(false));
        let mut workers: Vec<Worker> = Vec::new();
        loop {
            match reader.recv::<ClientMessage>().map_err(|error| error.to_string())? {
                ClientMessage::StartStream { request } => {
                    workers.clear();
                    let peer_ip = peer.ok_or("unknown client address")?.ip();
                    let udp_peer = SocketAddr::new(peer_ip, request.udp_port);
                    let started = self.start_stream(&request, udp_peer, &cipher, &keyframe_requested, &writer);
                    match started {
                        Ok((reply, started_workers)) => {
                            workers = started_workers;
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
        let wanted =
            VideoFormat { bitrate_kbps: negotiated.bitrate_kbps.min(self.config.max_bitrate_kbps), ..negotiated };
        let video = self.backend.open_video(&wanted)?;
        let format = negotiate(&video.format(), &request.capabilities);
        let color = video.source_color();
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
