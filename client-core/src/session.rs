//! A session with a server: connection, handshake, stream, statistics, stop.
//!
//! Three threads after [`Session::connect`]: UDP receive (decryption,
//! FEC, decoding, audio), control channel reading (pong, errors), ping
//! every second (clock sync, presence). The first one to see the
//! end of the session announces it once through [`SessionEvent::Ended`].

use std::fmt;
use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, Shutdown, SocketAddr, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, SyncSender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use miroar_protocol::audio::{AudioFormat, decode_pcm};
use miroar_protocol::control::{
    Channel, ChannelReader, ChannelWriter, ClientMessage, ErrorKind, HostStats, HostUpdate, HostUpdateState,
    ServerMessage, StreamRequest,
};
use miroar_protocol::crop::{Crop, CropRequest};
use miroar_protocol::crypto::{Key, PacketCipher};
use miroar_protocol::desktop_tuning::DesktopTuning;
use miroar_protocol::fec::{CompleteFrame, FrameAssembler};
use miroar_protocol::handshake::{self, HandshakeError, Identity};
use miroar_protocol::layout::Layout;
use miroar_protocol::logs::{LogPage, LogQuery};
use miroar_protocol::now_us;
use miroar_protocol::packet::PacketKind;
use miroar_protocol::video::{EncoderInfo, FormatLimit, HostDisplay, SourceColor, VideoFormat};
use serde::Serialize;

use crate::capabilities;
use crate::clock::ClockSync;
use crate::latency_report::LatencyReport;
use crate::network::{self, Binding};
use crate::platform::{self, AudioOutput, ConnectStep, FrameTimes, OutputError, Platform, StreamView, VideoOutput};
use crate::receive_drops::{self, ReceiveDrops};
use crate::recovery::{FrameRecovery, Request};
use crate::stats::{AudioStats, StatsWindow, StreamStats, TransferClock};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
/// Without a message from the server for this long (it answers every ping), the session is lost.
const CONTROL_TIMEOUT: Duration = Duration::from_secs(10);
/// The clock offset comes from one of the last exchanges (see [`ClockSync`]): at this pace, a few
/// seconds old at most, before the two clocks drift apart.
const PING_INTERVAL: Duration = Duration::from_millis(250);
const LOG_REPLY_TIMEOUT: Duration = Duration::from_secs(5);
const UDP_POLL: Duration = Duration::from_millis(50);
/// At most one keyframe request per interval: the encoder takes a frame to produce it.
const KEYFRAME_REQUEST_INTERVAL: Duration = Duration::from_millis(250);
/// Receive buffer: a keyframe of several MB arrives all at once.
const UDP_BUFFER: usize = 2048;
/// UDP socket queue, tried from the largest to the smallest. macOS gives 768 KB by
/// default, 12 ms at 500 Mbit/s: a slightly long decode is enough to lose packets, audio included.
/// Beyond `kern.ipc.maxsockbuf` (8 MB by default), it refuses.
const SOCKET_BUFFER_SIZES: [usize; 4] = [7 << 20, 4 << 20, 2 << 20, 1 << 20];
const LOSS_REPORT_INTERVAL: Duration = Duration::from_secs(10);
/// Sound packets arrive every 5 ms: a longer wait than this is logged, with where it came from.
const AUDIO_GAP_REPORTED: Duration = Duration::from_millis(30);
const AUDIO_GAP_REPORT_INTERVAL: Duration = Duration::from_secs(1);

pub struct SessionConfig {
    pub address: SocketAddr,
    pub me: Identity,
    /// Secret of a previous pairing with this server.
    pub secret: Option<Key>,
    pub format: VideoFormat,
    pub parity_percent: u8,
    pub audio: bool,
    /// [`HostDisplay::id`] of the display to watch; the host's default one otherwise.
    pub display: Option<String>,
    /// [`NetworkInterface::name`](crate::network::NetworkInterface) to connect and receive through;
    /// the system's choice otherwise.
    pub interface: Option<String>,
    /// The black side bars of a game hide by themselves; [`Session::set_crop`] changes it later.
    pub has_auto_crop: bool,
    /// Only the host's windows are to be shown; [`Session::hide_desktop`] changes it later.
    pub hides_desktop: bool,
    /// [`Session::tune_desktop`] changes it later.
    pub desktop_tuning: DesktopTuning,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "reason", rename_all = "camelCase")]
pub enum EndReason {
    Stopped,
    ServerClosed,
    #[serde(rename_all = "camelCase")]
    ServerError {
        kind: ErrorKind,
    },
    WindowClosed,
    #[serde(rename_all = "camelCase")]
    NetworkError {
        detail: String,
    },
    /// The host restarts to install the update this client asked for.
    HostUpdating,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum SessionEvent {
    Stats {
        stats: Box<StreamStats>,
    },
    /// The host's own update changed; never sent by a host older than this message.
    HostUpdate {
        update: HostUpdate,
    },
    /// What to hide of the picture changed: for [`StreamView::show_crop`].
    Crop {
        crop: Crop,
    },
    Ended {
        end: EndReason,
    },
}

pub type EventHandler = Arc<dyn Fn(SessionEvent) + Send + Sync>;

#[derive(Debug)]
pub enum SessionError {
    Connect(io::Error),
    /// The chosen network interface is absent, or has no address toward the host.
    Interface(String),
    Handshake(HandshakeError),
    Refused(ErrorKind),
    Output(OutputError),
}

impl SessionError {
    /// Stable code for the UI, which translates it.
    pub fn code(&self) -> String {
        match self {
            // Windows' firewall drops what it refuses: the host does not answer, rather than refuse.
            Self::Connect(error) if error.kind() == io::ErrorKind::TimedOut => "timedOut".to_owned(),
            Self::Connect(_) => "unreachable".to_owned(),
            Self::Interface(_) => "interfaceMissing".to_owned(),
            Self::Handshake(HandshakeError::Cancelled) => "cancelled".to_owned(),
            Self::Handshake(HandshakeError::Refused(kind)) | Self::Refused(kind) => {
                serde_json::to_value(kind).ok().and_then(|value| value.as_str().map(str::to_owned)).unwrap_or_default()
            }
            Self::Handshake(_) => "protocol".to_owned(),
            Self::Output(_) => "output".to_owned(),
        }
    }
}

impl fmt::Display for SessionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Connect(error) => write!(f, "cannot connect: {error}"),
            Self::Interface(name) => write!(f, "network interface {name:?} cannot reach the host"),
            Self::Handshake(error) => error.fmt(f),
            Self::Refused(kind) => write!(f, "refused by the host: {kind:?}"),
            Self::Output(error) => write!(f, "display: {error}"),
        }
    }
}

impl std::error::Error for SessionError {}

/// What the connection established; keep `secret` if it changed (new pairing).
#[derive(Debug, Clone)]
pub struct Connected {
    pub server: Identity,
    pub secret: Key,
    pub format: VideoFormat,
    pub audio: Option<AudioFormat>,
    pub color: Option<SourceColor>,
    pub displays: Vec<HostDisplay>,
    /// [`HostDisplay::id`] of the display being watched.
    pub display: Option<String>,
    /// The host's encoder, absent for a test pattern.
    pub encoder: Option<EncoderInfo>,
    /// What was lowered in the requested format, and why.
    pub limits: Vec<FormatLimit>,
    /// For [`StreamView::allow_hiding_desktop`], once [`Session::hide_desktop`] can be called.
    pub can_hide_desktop: bool,
}

type Writer = Arc<Mutex<ChannelWriter<TcpStream>>>;

struct Shared {
    stop: AtomicBool,
    has_ended: AtomicBool,
    on_event: EventHandler,
    writer: Writer,
    control: TcpStream,
    clock: Mutex<ClockSync>,
    /// The encoder's last report: average and maximum QP.
    host_stats: Mutex<Option<HostStats>>,
    /// One host log read at a time: its reply comes through the control thread.
    log_query: Mutex<()>,
    log_reply: Mutex<Option<SyncSender<LogPage>>>,
    /// `None` while the host has said nothing: it cannot update from here.
    host_update: Mutex<Option<HostUpdate>>,
    /// The host is installing the update asked for: its departure is expected.
    is_host_updating: AtomicBool,
    /// The host watches the side bars; the crop is only a choice by hand otherwise.
    can_crop: bool,
    can_hide_desktop: bool,
    /// The last request: whether the desktop is hidden, and how.
    hidden_desktop: Mutex<(bool, DesktopTuning)>,
}

impl Shared {
    fn send(&self, message: &ClientMessage) -> io::Result<()> {
        self.writer.lock().unwrap_or_else(|e| e.into_inner()).send(message)
    }

    /// Stops the session; only the first call is announced.
    fn end(&self, reason: EndReason) {
        self.stop.store(true, Ordering::Relaxed);
        let is_lost =
            matches!(reason, EndReason::ServerClosed | EndReason::NetworkError { .. } | EndReason::ServerError { .. });
        let reason =
            if is_lost && self.is_host_updating.load(Ordering::Acquire) { EndReason::HostUpdating } else { reason };
        if !self.has_ended.swap(true, Ordering::AcqRel) {
            if !matches!(reason, EndReason::ServerClosed | EndReason::HostUpdating) {
                let _ = self.send(&ClientMessage::Stop);
            }
            let _ = self.control.shutdown(Shutdown::Both);
            (self.on_event)(SessionEvent::Ended { end: reason });
        }
    }

    fn is_stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    fn host_update(&self) -> MutexGuard<'_, Option<HostUpdate>> {
        self.host_update.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn receive_host_update(&self, update: HostUpdate) {
        match update.state {
            HostUpdateState::Installing { .. } => self.is_host_updating.store(true, Ordering::Release),
            HostUpdateState::Failed { .. } => self.is_host_updating.store(false, Ordering::Release),
            _ => {}
        }
        *self.host_update() = Some(update.clone());
        (self.on_event)(SessionEvent::HostUpdate { update });
    }

    /// Only to a host that told its update state: an older one would end the session.
    fn send_update_request(&self, message: &ClientMessage) -> io::Result<()> {
        if self.host_update().is_none() {
            return Err(io::Error::new(io::ErrorKind::Unsupported, "this host cannot update from the client"));
        }
        self.send(message)
    }
}

pub struct Session {
    shared: Arc<Shared>,
    threads: Vec<JoinHandle<()>>,
}

impl Session {
    /// Connects, authenticates (or pairs: `ask_pin` is then called), starts the stream in `view`,
    /// which shows each step until then. Closing `view` meanwhile cancels the connection once its
    /// current step is over.
    pub fn connect(
        config: SessionConfig,
        view: &dyn StreamView,
        platform: &dyn Platform,
        ask_pin: &mut dyn FnMut() -> Option<String>,
        on_event: EventHandler,
    ) -> Result<(Self, Connected), SessionError> {
        view.show_step(ConnectStep::Host);
        let binding = interface_binding(&config)?;
        let stream = connect_control(config.address, binding).map_err(SessionError::Connect)?;
        stream.set_read_timeout(Some(CONTROL_TIMEOUT)).map_err(SessionError::Connect)?;
        let control = stream.try_clone().map_err(SessionError::Connect)?;
        let mut channel = Channel::from_tcp(stream).map_err(SessionError::Connect)?;
        let mut pair = || {
            view.show_step(ConnectStep::Pairing);
            ask_pin()
        };
        let outcome = handshake::client_handshake(&mut channel, &config.me, config.secret, &mut pair)
            .map_err(SessionError::Handshake)?;
        if view.is_closed() {
            return Err(SessionError::Handshake(HandshakeError::Cancelled));
        }
        view.show_step(ConnectStep::Video);

        let socket = bind_udp(config.address.ip(), binding).map_err(SessionError::Connect)?;
        let udp_port = socket.local_addr().map_err(SessionError::Connect)?.port();
        let request = StreamRequest {
            format: config.format,
            capabilities: capabilities::detect(),
            udp_port,
            audio: config.audio,
            parity_percent: config.parity_percent,
            display: config.display,
            crop: Some(CropRequest { is_automatic: config.has_auto_crop, side: None }),
            hides_desktop: Some(config.hides_desktop),
            desktop_tuning: Some(config.desktop_tuning),
        };
        channel.send(&ClientMessage::StartStream { request }).map_err(SessionError::Connect)?;
        let (
            format,
            parity_percent,
            audio,
            color,
            displays,
            display,
            encoder,
            limits,
            can_invalidate_frames,
            can_crop,
            can_hide_desktop,
        ) = match channel.recv::<ServerMessage>().map_err(SessionError::Connect)? {
            ServerMessage::StreamStarted {
                format,
                parity_percent,
                audio,
                color,
                displays,
                display,
                encoder,
                limits,
                can_invalidate_frames,
                can_crop,
                can_hide_desktop,
            } => (
                format,
                parity_percent,
                audio,
                color,
                displays,
                display,
                encoder,
                limits,
                can_invalidate_frames,
                can_crop,
                can_hide_desktop,
            ),
            ServerMessage::Error { kind, .. } => return Err(SessionError::Refused(kind)),
            _ => return Err(SessionError::Handshake(HandshakeError::Unexpected)),
        };
        log::info!(
            "Streaming from {:?}: {format:?}, parity {parity_percent}%, audio {audio:?}, display {color:?}, encoder {encoder:?}, losses repaired {}",
            outcome.server.name,
            if can_invalidate_frames { "by invalidating references" } else { "by keyframes" }
        );
        for limit in &limits {
            log::warn!("Format lowered: {}", limit.describe());
        }

        let mut video = view.start_video(&format, color.as_ref()).map_err(SessionError::Output)?;
        let audio_output = match audio.map(|format| platform.create_audio(&format)) {
            Some(Ok(output)) => Some(output),
            Some(Err(error)) => {
                log::warn!("Audio unavailable: {error}");
                None
            }
            None => None,
        };
        if audio_output.is_none() {
            video.audio_started();
        }

        let (reader, writer) = channel.split();
        let shared = Arc::new(Shared {
            stop: AtomicBool::new(false),
            has_ended: AtomicBool::new(false),
            on_event,
            writer: Arc::new(Mutex::new(writer)),
            control,
            clock: Mutex::new(ClockSync::default()),
            host_stats: Mutex::new(None),
            log_query: Mutex::new(()),
            log_reply: Mutex::new(None),
            host_update: Mutex::new(None),
            is_host_updating: AtomicBool::new(false),
            can_crop,
            can_hide_desktop,
            hidden_desktop: Mutex::new((config.hides_desktop, config.desktop_tuning)),
        });
        let receiver = MediaReceiver {
            shared: shared.clone(),
            socket,
            cipher: PacketCipher::new(&outcome.keys.media),
            assembler: FrameAssembler::default(),
            audio_assembler: FrameAssembler::default(),
            video,
            audio: audio_output,
            samples: Vec::new(),
            last_audio_index: None,
            audio_packets_lost: 0,
            audio_glitches_logged: 0,
            last_keyframe_request: None,
            recovery: FrameRecovery::new(can_invalidate_frames),
            loss_report: LossReport::new(Instant::now()),
            latency_report: LatencyReport::new(Instant::now()),
            audio_gaps: AudioGaps::default(),
            transfer: TransferClock::default(),
            last_publish: Instant::now(),
        };
        let threads = vec![
            spawn("miroar-receive", move || receiver.run()),
            spawn_control_reader(shared.clone(), reader),
            spawn_pinger(shared.clone()),
        ];
        let connected = Connected {
            server: outcome.server,
            secret: outcome.secret,
            format,
            audio,
            color,
            displays,
            display,
            encoder,
            limits,
            can_hide_desktop,
        };
        Ok((Self { shared, threads }, connected))
    }

    pub fn request_keyframe(&self) {
        let _ = self.shared.send(&ClientMessage::RequestKeyframe);
    }

    /// A page of the host's logs; an error if the host does not answer in time.
    pub fn read_host_logs(&self, query: LogQuery) -> io::Result<LogPage> {
        let _one_at_a_time = self.shared.log_query.lock().unwrap_or_else(|e| e.into_inner());
        let (reply, page) = mpsc::sync_channel(1);
        *self.shared.log_reply.lock().unwrap_or_else(|e| e.into_inner()) = Some(reply);
        self.shared.send(&ClientMessage::ReadLogs { query })?;
        page.recv_timeout(LOG_REPLY_TIMEOUT).map_err(|_| io::Error::from(io::ErrorKind::TimedOut))
    }

    /// The host's last update state; `None` for a host that cannot update from the client.
    pub fn host_update(&self) -> Option<HostUpdate> {
        self.shared.host_update().clone()
    }

    /// The host looks for a new version; its state comes back as [`SessionEvent::HostUpdate`].
    pub fn check_host_update(&self) -> io::Result<()> {
        self.shared.send_update_request(&ClientMessage::CheckHostUpdate)
    }

    /// The host installs its ready version and restarts: the session then ends with
    /// [`EndReason::HostUpdating`], unless the install fails ([`HostUpdateState::Failed`]).
    pub fn install_host_update(&self) -> io::Result<()> {
        self.shared.is_host_updating.store(true, Ordering::Release);
        let sent = self.shared.send_update_request(&ClientMessage::InstallHostUpdate);
        if sent.is_err() {
            self.shared.is_host_updating.store(false, Ordering::Release);
        }
        sent
    }

    /// The host moves to this update channel and looks for its version; its state then comes back with
    /// [`HostUpdate::channel`].
    pub fn set_host_channel(&self, channel: &str) -> io::Result<()> {
        if self.host_update().is_none_or(|update| update.channel.is_none()) {
            return Err(io::Error::new(io::ErrorKind::Unsupported, "this host has no update channels"));
        }
        self.shared.send(&ClientMessage::FollowChannel { channel: channel.to_owned() })
    }

    /// What to hide of the picture, answered by [`SessionEvent::Crop`]: by the host, which shows it all
    /// again when something appears in a hidden bar, or here for a host that does not watch them.
    pub fn set_crop(&self, request: CropRequest) -> io::Result<()> {
        if self.shared.can_crop {
            return self.shared.send(&ClientMessage::Crop { request });
        }
        let crop = Crop { side: request.side.unwrap_or(0), found: 0 };
        (self.shared.on_event)(SessionEvent::Crop { crop });
        Ok(())
    }

    /// While the desktop is hidden, each frame comes with where the host's windows are. Nothing changes with
    /// a host that cannot tell.
    pub fn hide_desktop(&self, is_hidden: bool) -> io::Result<()> {
        self.request_desktop(|desktop| desktop.0 = is_hidden)
    }

    /// Changes how the host cuts its windows out, at once if its desktop is hidden.
    pub fn tune_desktop(&self, tuning: DesktopTuning) -> io::Result<()> {
        self.request_desktop(|desktop| desktop.1 = tuning)
    }

    fn request_desktop(&self, change: impl FnOnce(&mut (bool, DesktopTuning))) -> io::Result<()> {
        let mut desktop = self.shared.hidden_desktop.lock().unwrap_or_else(|e| e.into_inner());
        let before = *desktop;
        change(&mut desktop);
        if *desktop == before || !self.shared.can_hide_desktop {
            return Ok(());
        }
        let (is_hidden, tuning) = *desktop;
        self.shared.send(&ClientMessage::HideDesktop { is_hidden, tuning: Some(tuning) })
    }

    pub fn stop(self) {
        drop(self);
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.shared.end(EndReason::Stopped);
        for handle in self.threads.drain(..) {
            let _ = handle.join();
        }
    }
}

fn spawn(name: &str, run: impl FnOnce() + Send + 'static) -> JoinHandle<()> {
    thread::Builder::new().name(name.to_owned()).spawn(run).expect("spawn session thread")
}

fn interface_binding(config: &SessionConfig) -> Result<Option<Binding>, SessionError> {
    let Some(name) = &config.interface else {
        return Ok(None);
    };
    let binding = network::binding(name, config.address.ip()).ok_or_else(|| SessionError::Interface(name.clone()))?;
    log::info!("Connecting through interface {name:?} from {}", binding.address);
    Ok(Some(binding))
}

fn connect_control(address: SocketAddr, binding: Option<Binding>) -> io::Result<TcpStream> {
    match binding {
        Some(binding) => network::connect(address, binding, CONNECT_TIMEOUT),
        None => TcpStream::connect_timeout(&address, CONNECT_TIMEOUT),
    }
}

fn bind_udp(server: IpAddr, binding: Option<Binding>) -> io::Result<UdpSocket> {
    let any = match server {
        IpAddr::V4(_) => IpAddr::V4(Ipv4Addr::UNSPECIFIED),
        IpAddr::V6(_) => IpAddr::V6(Ipv6Addr::UNSPECIFIED),
    };
    let socket = match binding {
        Some(binding) => network::bind_udp(binding)?,
        None => UdpSocket::bind((any, 0))?,
    };
    socket.set_read_timeout(Some(UDP_POLL))?;
    enlarge_receive_buffer(&socket);
    Ok(socket)
}

fn enlarge_receive_buffer(socket: &UdpSocket) {
    let socket = socket2::SockRef::from(socket);
    if !SOCKET_BUFFER_SIZES.iter().any(|&size| socket.set_recv_buffer_size(size).is_ok()) {
        log::warn!("UDP receive buffer enlargement refused, using default size");
    }
    if let Ok(size) = socket.recv_buffer_size() {
        log::info!("UDP receive buffer: {} KB", size / 1024);
    }
}

fn spawn_control_reader(shared: Arc<Shared>, mut reader: ChannelReader<TcpStream>) -> JoinHandle<()> {
    spawn("miroar-control", move || {
        while !shared.is_stopped() {
            match reader.recv::<ServerMessage>() {
                Ok(ServerMessage::Pong { client_time_us, server_time_us }) => {
                    shared.clock.lock().unwrap_or_else(|e| e.into_inner()).record(
                        client_time_us,
                        server_time_us,
                        now_us(),
                    );
                }
                Ok(ServerMessage::HostStats(stats)) => {
                    *shared.host_stats.lock().unwrap_or_else(|e| e.into_inner()) = Some(stats);
                }
                Ok(ServerMessage::Logs { page }) => {
                    if let Some(reply) = shared.log_reply.lock().unwrap_or_else(|e| e.into_inner()).take() {
                        let _ = reply.try_send(page);
                    }
                }
                Ok(ServerMessage::HostUpdate { update }) => shared.receive_host_update(update),
                Ok(ServerMessage::Crop { crop }) => (shared.on_event)(SessionEvent::Crop { crop }),
                Ok(ServerMessage::Error { kind, .. }) => return shared.end(EndReason::ServerError { kind }),
                Ok(_) => {}
                Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => {
                    return shared.end(EndReason::ServerClosed);
                }
                Err(error) => {
                    if !shared.is_stopped() {
                        shared.end(EndReason::NetworkError { detail: error.to_string() });
                    }
                    return;
                }
            }
        }
    })
}

fn spawn_pinger(shared: Arc<Shared>) -> JoinHandle<()> {
    spawn("miroar-ping", move || {
        let mut next = Instant::now();
        while !shared.is_stopped() {
            if Instant::now() >= next {
                if let Err(error) = shared.send(&ClientMessage::Ping { client_time_us: now_us() }) {
                    return shared.end(EndReason::NetworkError { detail: error.to_string() });
                }
                next += PING_INTERVAL;
            }
            thread::sleep(Duration::from_millis(50));
        }
    })
}

struct MediaReceiver {
    shared: Arc<Shared>,
    socket: UdpSocket,
    cipher: PacketCipher,
    /// One reassembler per type: video and audio each have their own numbering.
    assembler: FrameAssembler,
    audio_assembler: FrameAssembler,
    video: Box<dyn VideoOutput>,
    audio: Option<Box<dyn AudioOutput>>,
    samples: Vec<i16>,
    last_audio_index: Option<u32>,
    audio_packets_lost: u64,
    audio_glitches_logged: u64,
    last_keyframe_request: Option<Instant>,
    recovery: FrameRecovery,
    loss_report: LossReport,
    latency_report: LatencyReport,
    audio_gaps: AudioGaps,
    transfer: TransferClock,
    last_publish: Instant,
}

impl MediaReceiver {
    fn run(mut self) {
        platform::raise_thread_priority();
        self.receive();
        self.latency_report.finish();
    }

    fn receive(&mut self) {
        let mut buffer = [0u8; UDP_BUFFER];
        let mut window = StatsWindow::new(Instant::now());
        while !self.shared.is_stopped() {
            if self.video.is_closed() {
                return self.shared.end(EndReason::WindowClosed);
            }
            let received = self.socket.recv(&mut buffer);
            let start = Instant::now();
            match received {
                Ok(len) => self.handle_datagram(&mut buffer[..len], &mut window),
                Err(error) if matches!(error.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => {}
                Err(error) => return self.shared.end(EndReason::NetworkError { detail: error.to_string() }),
            }
            if let Some(stats) = window.take(Instant::now()) {
                self.publish(stats);
            }
            self.audio_gaps.handled(start.elapsed());
        }
    }

    fn handle_datagram(&mut self, datagram: &mut [u8], window: &mut StatsWindow) {
        let Ok((header, payload)) = self.cipher.open_datagram(datagram) else {
            return;
        };
        match header.kind {
            PacketKind::Video => {
                let now = Instant::now();
                self.transfer.datagram(header.frame_index, now);
                let complete = self.assembler.push(&header, payload);
                if let Some(first) = self.assembler.take_first_lost() {
                    self.report_loss(first);
                }
                if let Some(frame) = complete {
                    let received_us = now_us();
                    let host_shown_us = self.client_time_us(frame.capture_time_us);
                    let age = host_shown_us.map(|shown| received_us as i64 - shown as i64);
                    window.record_frame(frame.data.len(), age, self.transfer.completed(frame.frame_index, now));
                    self.audio_gaps.video_arrived(age);
                    self.show(frame, FrameTimes { host_shown_us, received_us });
                }
            }
            PacketKind::Audio => {
                if let Some(frame) = self.audio_assembler.push(&header, payload) {
                    let age = self.capture_age_us(frame.capture_time_us);
                    self.audio_gaps.audio_arrived(Instant::now(), age);
                    if self.last_audio_index.is_none() {
                        self.video.audio_started();
                    }
                    self.play(&frame);
                }
            }
        }
    }

    fn capture_age_us(&self, capture_time_us: u64) -> Option<i64> {
        self.shared.clock.lock().unwrap_or_else(|e| e.into_inner()).age_us(capture_time_us, now_us())
    }

    fn client_time_us(&self, server_time_us: u64) -> Option<u64> {
        self.shared.clock.lock().unwrap_or_else(|e| e.into_inner()).to_client_us(server_time_us)
    }

    fn show(&mut self, mut frame: CompleteFrame, times: FrameTimes) {
        if !self.recovery.accepts(frame.frame_index, frame.is_keyframe, frame.is_recovery) {
            if self.recovery.needs_keyframe(Instant::now()) {
                self.request_keyframe();
            }
            return;
        }
        let frame_index = frame.frame_index;
        let layout = if frame.has_layout { Layout::take_from(&mut frame.data) } else { None };
        if frame.has_layout && layout.is_none() {
            log::warn!("Frame {frame_index}: unreadable window layout");
        }
        match self.video.submit(frame, times, layout) {
            Ok(()) => {}
            Err(OutputError::NeedKeyframe) => {
                self.recovery.decoder_failed();
                self.request_keyframe();
            }
            Err(OutputError::Failed(detail)) => log::warn!("Frame {frame_index}: {detail}"),
        }
    }

    fn play(&mut self, frame: &CompleteFrame) {
        let missing = self.last_audio_index.map_or(0, |last| frame.frame_index.wrapping_sub(last).wrapping_sub(1));
        self.last_audio_index = Some(frame.frame_index);
        self.audio_packets_lost += u64::from(missing);
        if let Some(audio) = &mut self.audio {
            self.samples.clear();
            self.samples.extend(decode_pcm(&frame.data));
            audio.push(&self.samples, frame.capture_time_us, missing);
        }
    }

    fn audio_stats(&mut self) -> Option<AudioStats> {
        let mut stats = self.audio.as_ref()?.stats()?;
        stats.packets_lost = self.audio_packets_lost;
        if stats.glitches() > self.audio_glitches_logged {
            self.audio_glitches_logged = stats.glitches();
            log::info!(
                "Audio: {} underruns, {} overflows, {} packets lost; buffer {:.1} ms (target {:.1}), drift {:+.0} ppm, longest gap between arrivals {:.1?} ms, between renders {:.1?} ms",
                stats.underruns,
                stats.overflows,
                stats.packets_lost,
                stats.buffer_ms,
                stats.target_ms,
                stats.drift_ppm,
                stats.arrival_gap_ms,
                stats.render_gap_ms
            );
        }
        Some(stats)
    }

    /// Frames from `first` on cannot be decoded: the next ones reference them.
    fn report_loss(&mut self, first: u32) {
        let newest = self.assembler.newest_frame().unwrap_or(first);
        match self.recovery.lost(first, newest, Instant::now()) {
            Request::Keyframe => self.request_keyframe(),
            Request::FramesLost { first, last } => {
                log::debug!("Frames lost from {first} on (newest {last}): asking for a recovery frame");
                let _ = self.shared.send(&ClientMessage::FramesLost { first, last });
            }
        }
    }

    fn request_keyframe(&mut self) {
        let is_due = self.last_keyframe_request.is_none_or(|last| last.elapsed() >= KEYFRAME_REQUEST_INTERVAL);
        if is_due {
            self.last_keyframe_request = Some(Instant::now());
            let _ = self.shared.send(&ClientMessage::RequestKeyframe);
        }
    }

    fn publish(&mut self, mut stats: StreamStats) {
        stats.frames_lost = self.assembler.frames_lost();
        stats.frames_recovered = self.assembler.frames_recovered();
        let now = Instant::now();
        let seconds = now.duration_since(self.last_publish).as_secs_f64().max(f64::EPSILON);
        self.last_publish = now;
        if let Some(counts) = self.video.take_counts() {
            stats.decoded_fps = Some(counts.decoded as f64 / seconds);
            stats.presented_fps = Some(counts.presented as f64 / seconds);
            stats.decode_ms = counts.decode_ms;
            stats.display_ms = counts.display_ms;
            stats.is_display_uncertain = counts.is_display_uncertain;
            stats.unevenness_ms = counts.unevenness_ms;
            stats.total_latency_ms = counts.total_latency_ms;
            stats.display_hz = counts.display_hz;
        }
        stats.rtt_ms =
            self.shared.clock.lock().unwrap_or_else(|e| e.into_inner()).rtt_us().map(|rtt| rtt as f64 / 1000.0);
        stats.host = *self.shared.host_stats.lock().unwrap_or_else(|e| e.into_inner());
        stats.audio = self.audio_stats();
        self.loss_report.update(now, self.assembler.shards_recovered(), self.audio_packets_lost);
        self.latency_report.add(now, &stats);
        self.video.show_stats(&stats);
        (self.shared.on_event)(SessionEvent::Stats { stats: Box::new(stats) });
    }
}

/// Where datagrams go missing, logged every [`LOSS_REPORT_INTERVAL`] when any did: repaired
/// or lost on arrival, and the drops the client's system counted before the session read them.
struct LossReport {
    started: Instant,
    video_shards: u64,
    audio_packets: u64,
    drops: Option<ReceiveDrops>,
}

impl LossReport {
    fn new(now: Instant) -> Self {
        Self { started: now, video_shards: 0, audio_packets: 0, drops: receive_drops::read() }
    }

    fn update(&mut self, now: Instant, video_shards: u64, audio_packets: u64) {
        if now.duration_since(self.started) >= LOSS_REPORT_INTERVAL {
            let drops = receive_drops::read();
            let system = drops.zip(self.drops).map(|(current, earlier)| current.since(&earlier));
            let video = video_shards.saturating_sub(self.video_shards);
            let audio = audio_packets.saturating_sub(self.audio_packets);
            if video > 0 || audio > 0 || system.is_some_and(|system| system != ReceiveDrops::default()) {
                let system = system.map_or_else(
                    || "unknown".to_owned(),
                    |system| {
                        format!(
                            "{} (socket queues full), {} (network interfaces)",
                            system.socket_full, system.interfaces
                        )
                    },
                );
                log::info!(
                    "Losses over the last {}s: {video} video datagrams repaired by parity, {audio} sound packets lost; dropped by the client system: {system}",
                    LOSS_REPORT_INTERVAL.as_secs()
                );
            }
            *self = Self { started: now, video_shards, audio_packets, drops };
        }
    }
}

/// Logs each long wait between two sound packets with what tells where they were held: a packet
/// captured long before it arrived while video kept arriving fresh was held by the host's sound
/// path; both old means the whole stream was, and the receive loop's longest stall says whether
/// the client was the one holding it.
#[derive(Default)]
struct AudioGaps {
    last_arrival: Option<Instant>,
    last_report: Option<Instant>,
    longest_handling: Duration,
    video_age_us: Option<i64>,
}

impl AudioGaps {
    fn handled(&mut self, length: Duration) {
        self.longest_handling = self.longest_handling.max(length);
    }

    fn video_arrived(&mut self, age_us: Option<i64>) {
        self.video_age_us = age_us;
    }

    fn audio_arrived(&mut self, now: Instant, age_us: Option<i64>) {
        let gap = self.last_arrival.replace(now).map(|last| now.duration_since(last));
        let is_due = self.last_report.is_none_or(|last| now.duration_since(last) >= AUDIO_GAP_REPORT_INTERVAL);
        if let Some(gap) = gap
            && gap >= AUDIO_GAP_REPORTED
            && is_due
        {
            self.last_report = Some(now);
            log::info!(
                "Sound packet arrived {:.1} ms after the previous one, {} after its capture (last video frame: {}); longest receive loop stall {:.1} ms",
                gap.as_secs_f64() * 1000.0,
                age_text(age_us),
                age_text(self.video_age_us),
                self.longest_handling.as_secs_f64() * 1000.0
            );
        }
        self.longest_handling = Duration::ZERO;
    }
}

fn age_text(age_us: Option<i64>) -> String {
    age_us.map_or_else(|| "unknown".to_owned(), |age| format!("{:.1} ms", age as f64 / 1000.0))
}
