//! Envoi du flux : boucles vidéo et son, découpage avec FEC, chiffrement, UDP.

use std::io;
use std::net::{SocketAddr, UdpSocket};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use miroar_protocol::audio::encode_pcm;
use miroar_protocol::control::HostStats;
use miroar_protocol::crypto::PacketCipher;
use miroar_protocol::fec::{FecEncoder, FrameInfo, MAX_DATAGRAM_LEN};
use miroar_protocol::now_us;
use miroar_protocol::packet::PacketKind;
use quinn_udp::{Transmit, UdpSocketState};

use crate::media::{AudioStream, MediaError, VideoStream};

/// Attente maximale d'une image ou d'un paquet de son avant de revérifier l'arrêt.
const POLL: Duration = Duration::from_millis(100);

pub struct PacketSender {
    cipher: PacketCipher,
    fec: FecEncoder,
    datagram: Vec<u8>,
    batch: DatagramBatch,
}

impl PacketSender {
    pub fn new(socket: UdpSocket, peer: SocketAddr, cipher: PacketCipher) -> Self {
        enlarge_send_buffer(&socket);
        let batch = DatagramBatch::new(socket, peer);
        Self { cipher, fec: FecEncoder::default(), datagram: Vec::with_capacity(MAX_DATAGRAM_LEN), batch }
    }

    /// Envoie une image (ou un paquet de son) ; rend le nombre de datagrammes.
    pub fn send(&mut self, frame: FrameInfo, data: &[u8], parity_percent: u8) -> io::Result<usize> {
        let encoded = self.fec.encode(frame, data, parity_percent).map_err(io::Error::other)?;
        for (header, shard) in encoded.shards() {
            self.cipher.seal_datagram(&header, shard, &mut self.datagram);
            self.batch.push(&self.datagram)?;
        }
        self.batch.flush()?;
        Ok(encoded.len())
    }
}

/// Un envoi groupé reste sous 64 Ko, la limite de la segmentation UDP des systèmes.
const MAX_BATCH_DATAGRAMS: usize = u16::MAX as usize / MAX_DATAGRAM_LEN;

/// Datagrammes de même taille confiés au système en un seul appel, qui les découpe lui-même
/// (segmentation UDP) : à 500 Mbit/s, des dizaines de milliers d'appels en moins par seconde.
/// Sans cette segmentation, un appel par datagramme.
struct DatagramBatch {
    socket: UdpSocket,
    state: Option<UdpSocketState>,
    peer: SocketAddr,
    buffer: Vec<u8>,
    datagram_len: usize,
    max_datagrams: usize,
}

impl DatagramBatch {
    fn new(socket: UdpSocket, peer: SocketAddr) -> Self {
        let state = UdpSocketState::new((&socket).into())
            .inspect_err(|error| log::warn!("Batched UDP send unavailable ({error})"))
            .ok();
        let max_datagrams = state.as_ref().map_or(1, |state| state.max_gso_segments().min(MAX_BATCH_DATAGRAMS));
        log::info!("UDP send: up to {max_datagrams} datagram(s) per call");
        Self {
            socket,
            state,
            peer,
            buffer: Vec::with_capacity(max_datagrams * MAX_DATAGRAM_LEN),
            datagram_len: 0,
            max_datagrams,
        }
    }

    fn push(&mut self, datagram: &[u8]) -> io::Result<()> {
        if datagram.len() != self.datagram_len {
            self.flush()?;
            self.datagram_len = datagram.len();
        }
        self.buffer.extend_from_slice(datagram);
        if self.buffer.len() >= self.datagram_len * self.max_datagrams {
            self.flush()?;
        }
        Ok(())
    }

    fn flush(&mut self) -> io::Result<()> {
        let result = if self.buffer.is_empty() { Ok(()) } else { self.send_buffer() };
        self.buffer.clear();
        result
    }

    fn send_buffer(&mut self) -> io::Result<()> {
        if self.max_datagrams > 1 && self.buffer.len() > self.datagram_len {
            match self.send_segmented() {
                Ok(()) => return Ok(()),
                Err(error) => {
                    log::warn!("Batched UDP send refused ({error}): falling back to one datagram per call");
                    self.max_datagrams = 1;
                }
            }
        }
        for datagram in self.buffer.chunks(self.datagram_len) {
            self.socket.send_to(datagram, self.peer)?;
        }
        Ok(())
    }

    fn send_segmented(&self) -> io::Result<()> {
        let state = self.state.as_ref().ok_or_else(|| io::Error::other("segmentation indisponible"))?;
        let transmit = Transmit {
            destination: self.peer,
            ecn: None,
            contents: &self.buffer,
            segment_size: Some(self.datagram_len),
            src_ip: None,
        };
        state.try_send((&self.socket).into(), &transmit)
    }
}

/// Une image de 500 Mbit/s à 165 i/s fait près de 400 Ko : elle doit tenir d'un coup dans la file du système.
const SEND_BUFFER: usize = 4 * 1024 * 1024;

fn enlarge_send_buffer(socket: &UdpSocket) {
    if let Err(error) = socket2::SockRef::from(socket).set_send_buffer_size(SEND_BUFFER) {
        log::warn!("UDP send buffer enlargement refused ({error}), using default size");
    }
}

/// Ce que les boucles signalent à la session : une erreur arrête le flux.
pub type ErrorHandler = Arc<dyn Fn(MediaError) + Send + Sync>;

/// Bilan de l'hôte, une fois par seconde.
pub type StatsHandler = Box<dyn Fn(HostStats) + Send>;

const STATS_INTERVAL: Duration = Duration::from_secs(1);

/// Images encodées en attente d'envoi : au-delà, l'encodage attend le réseau. Jeter une image
/// encodée casserait les suivantes, qui la prennent pour référence.
const SEND_QUEUE: usize = 2;

/// Mesures de l'hôte sur une fenêtre d'une seconde.
struct HostWindow {
    start: Instant,
    encoded: u32,
    encode_us_sum: u64,
    encode_us_max: u64,
    sent: u32,
    send_us_sum: u64,
    qp_frames: u32,
    qp_sum: u64,
    qp_max: u32,
}

impl HostWindow {
    fn new(now: Instant) -> Self {
        Self {
            start: now,
            encoded: 0,
            encode_us_sum: 0,
            encode_us_max: 0,
            sent: 0,
            send_us_sum: 0,
            qp_frames: 0,
            qp_sum: 0,
            qp_max: 0,
        }
    }

    fn record_encoded(&mut self, encode_us: u64, qp: Option<u32>) {
        self.encoded += 1;
        self.encode_us_sum += encode_us;
        self.encode_us_max = self.encode_us_max.max(encode_us);
        if let Some(qp) = qp {
            self.qp_frames += 1;
            self.qp_sum += u64::from(qp);
            self.qp_max = self.qp_max.max(qp);
        }
    }

    fn record_sent(&mut self, send_time: Duration) {
        self.sent += 1;
        self.send_us_sum += send_time.as_micros() as u64;
    }

    fn is_due(&self, now: Instant) -> bool {
        now.duration_since(self.start) >= STATS_INTERVAL
    }

    /// Le bilan de la fenêtre écoulée ; repart à zéro.
    fn take(&mut self, now: Instant, screen_frames: Option<u32>, has_gpu_priority: bool) -> HostStats {
        let seconds = now.duration_since(self.start).as_secs_f64().max(f64::EPSILON);
        let per_second = |count: u32| (f64::from(count) / seconds).round().min(f64::from(u16::MAX)) as u16;
        let average = |sum: u64, count: u32| if count == 0 { 0 } else { sum / u64::from(count) };
        let saturate = |value: u64| u32::try_from(value).unwrap_or(u32::MAX);
        let qp = |value: u64| u16::try_from(value).unwrap_or(u16::MAX);
        let has_qp = self.qp_frames > 0;
        let stats = HostStats {
            screen_fps: screen_frames.map(per_second),
            encoded_fps: per_second(self.encoded),
            encode_us: saturate(average(self.encode_us_sum, self.encoded)),
            encode_us_max: saturate(self.encode_us_max),
            send_us: saturate(average(self.send_us_sum, self.sent)),
            qp_average: has_qp.then(|| qp(average(self.qp_sum, self.qp_frames))),
            qp_max: has_qp.then(|| qp(u64::from(self.qp_max))),
            has_gpu_priority,
        };
        *self = Self::new(now);
        stats
    }
}

/// Une boucle d'envoi, arrêtée à la destruction.
pub struct Worker {
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl Worker {
    fn spawn(name: &str, run: impl FnOnce(Arc<AtomicBool>) + Send + 'static) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let handle = thread::Builder::new().name(name.to_owned()).spawn(move || run(flag)).expect("spawn send thread");
        Self { stop, handle: Some(handle) }
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

struct Outgoing {
    info: FrameInfo,
    data: Vec<u8>,
}

/// Une image partie : son tampon revient à l'encodage, avec la durée de l'envoi.
struct Sent {
    data: Vec<u8>,
    send_time: Duration,
}

/// Deux fils : l'encodage de l'image suivante avance pendant l'envoi de la précédente.
pub fn spawn_video(
    stream: Box<dyn VideoStream>,
    sender: PacketSender,
    parity_percent: u8,
    keyframe_requested: Arc<AtomicBool>,
    on_error: ErrorHandler,
    on_stats: StatsHandler,
) -> Vec<Worker> {
    let (outgoing_tx, outgoing_rx) = mpsc::sync_channel(SEND_QUEUE);
    let (sent_tx, sent_rx) = mpsc::channel();
    let encoder = Worker::spawn("miroar-video", move |stop| {
        let loop_state = EncodeLoop { stream, keyframe_requested, on_error, on_stats, outgoing_tx, sent_rx };
        loop_state.run(&stop);
    });
    let sending =
        Worker::spawn("miroar-send", move |stop| send_loop(sender, parity_percent, &outgoing_rx, &sent_tx, &stop));
    vec![encoder, sending]
}

struct EncodeLoop {
    stream: Box<dyn VideoStream>,
    keyframe_requested: Arc<AtomicBool>,
    on_error: ErrorHandler,
    on_stats: StatsHandler,
    outgoing_tx: SyncSender<Outgoing>,
    sent_rx: Receiver<Sent>,
}

impl EncodeLoop {
    fn run(mut self, stop: &AtomicBool) {
        let mut frame_index = 0u32;
        let mut window = HostWindow::new(Instant::now());
        let mut buffers: Vec<Vec<u8>> = Vec::new();
        while !stop.load(Ordering::Relaxed) {
            for sent in self.sent_rx.try_iter() {
                window.record_sent(sent.send_time);
                buffers.push(sent.data);
            }
            let now = Instant::now();
            if window.is_due(now) {
                let screen_frames = self.stream.take_screen_frames();
                (self.on_stats)(window.take(now, screen_frames, self.stream.has_gpu_priority()));
            }
            let force_keyframe = self.keyframe_requested.swap(false, Ordering::Relaxed);
            let frame = match self.stream.next_frame(POLL, force_keyframe) {
                Ok(Some(frame)) => frame,
                Ok(None) => continue,
                Err(error) => return (self.on_error)(error),
            };
            let encode_us = now_us().saturating_sub(frame.capture_time_us);
            window.record_encoded(encode_us, frame.qp);
            let mut data = buffers.pop().unwrap_or_default();
            data.clear();
            data.extend_from_slice(frame.data);
            let info = FrameInfo {
                kind: PacketKind::Video,
                frame_index,
                capture_time_us: frame.capture_time_us,
                is_keyframe: frame.is_keyframe,
            };
            if self.outgoing_tx.send(Outgoing { info, data }).is_err() {
                return;
            }
            frame_index = frame_index.wrapping_add(1);
        }
    }
}

fn send_loop(
    mut sender: PacketSender,
    parity_percent: u8,
    outgoing: &Receiver<Outgoing>,
    sent: &mpsc::Sender<Sent>,
    stop: &AtomicBool,
) {
    while !stop.load(Ordering::Relaxed) {
        let frame = match outgoing.recv_timeout(POLL) {
            Ok(frame) => frame,
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        let start = Instant::now();
        if let Err(error) = sender.send(frame.info, &frame.data, parity_percent) {
            log::warn!("Cannot send frame {}: {error}", frame.info.frame_index);
        }
        if sent.send(Sent { data: frame.data, send_time: start.elapsed() }).is_err() {
            return;
        }
    }
}

pub fn spawn_audio(mut stream: Box<dyn AudioStream>, mut sender: PacketSender, on_error: ErrorHandler) -> Worker {
    Worker::spawn("miroar-audio", move |stop| {
        let (mut samples, mut bytes) = (Vec::new(), Vec::new());
        let mut sequence = 0u32;
        while !stop.load(Ordering::Relaxed) {
            let capture_time_us = match stream.next_packet(&mut samples, POLL) {
                Ok(Some(time)) => time,
                Ok(None) => continue,
                Err(error) => return on_error(error),
            };
            encode_pcm(&samples, &mut bytes);
            let info =
                FrameInfo { kind: PacketKind::Audio, frame_index: sequence, capture_time_us, is_keyframe: false };
            if let Err(error) = sender.send(info, &bytes, 0) {
                log::warn!("Cannot send audio: {error}");
            }
            sequence = sequence.wrapping_add(1);
        }
    })
}

#[cfg(test)]
mod tests {
    use miroar_protocol::fec::FrameAssembler;

    use super::*;

    #[test]
    fn host_window_sums_up_one_second() {
        let start = Instant::now();
        let mut window = HostWindow::new(start);
        for (encode_us, qp) in [(2000, 10), (4000, 20), (6000, 30)] {
            window.record_encoded(encode_us, Some(qp));
        }
        window.record_sent(Duration::from_micros(1000));
        window.record_sent(Duration::from_micros(3000));
        assert!(!window.is_due(start + Duration::from_millis(500)));
        let now = start + STATS_INTERVAL;
        assert!(window.is_due(now));
        let stats = window.take(now, Some(165), true);
        assert_eq!(
            stats,
            HostStats {
                screen_fps: Some(165),
                encoded_fps: 3,
                encode_us: 4000,
                encode_us_max: 6000,
                send_us: 2000,
                qp_average: Some(20),
                qp_max: Some(30),
                has_gpu_priority: true,
            }
        );
        let empty = window.take(now + STATS_INTERVAL, None, false);
        assert_eq!(empty, HostStats::default());
    }

    fn receive_frame(receiver: &UdpSocket, cipher: &PacketCipher, datagrams: usize) -> Vec<u8> {
        let mut assembler = FrameAssembler::default();
        let mut buffer = [0u8; MAX_DATAGRAM_LEN];
        let mut complete = None;
        for _ in 0..datagrams {
            let len = receiver.recv(&mut buffer).unwrap();
            assert!(len <= MAX_DATAGRAM_LEN);
            let (header, payload) = cipher.open_datagram(&mut buffer[..len]).unwrap();
            complete = complete.or(assembler.push(&header, payload));
        }
        complete.expect("image reconstruite").data
    }

    fn loopback(cipher: &PacketCipher) -> (UdpSocket, PacketSender) {
        let receiver = UdpSocket::bind("127.0.0.1:0").unwrap();
        receiver.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        socket2::SockRef::from(&receiver).set_recv_buffer_size(4 * 1024 * 1024).unwrap();
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        let sender = PacketSender::new(socket, receiver.local_addr().unwrap(), cipher.clone());
        (receiver, sender)
    }

    #[test]
    fn sends_encrypted_shards_over_loopback() {
        let cipher = PacketCipher::new(&[4; 32]);
        let (receiver, mut sender) = loopback(&cipher);

        let data: Vec<u8> = (0..5000u32).map(|value| value as u8).collect();
        let frame = FrameInfo { kind: PacketKind::Video, frame_index: 3, capture_time_us: 99, is_keyframe: true };
        let sent = sender.send(frame, &data, 25).unwrap();
        assert_eq!(sent, 6);
        assert_eq!(receive_frame(&receiver, &cipher, sent), data);
    }

    #[test]
    fn frames_larger_than_one_batch_arrive_whole() {
        let cipher = PacketCipher::new(&[5; 32]);
        let (receiver, mut sender) = loopback(&cipher);

        let data: Vec<u8> = (0..400_000u32).map(|value| (value * 7) as u8).collect();
        let frame = FrameInfo { kind: PacketKind::Video, frame_index: 1, capture_time_us: 5, is_keyframe: false };
        let sent = sender.send(frame, &data, 10).unwrap();
        assert!(sent > 2 * MAX_BATCH_DATAGRAMS);
        assert_eq!(receive_frame(&receiver, &cipher, sent), data);

        let audio = FrameInfo { kind: PacketKind::Audio, frame_index: 0, capture_time_us: 6, is_keyframe: false };
        assert_eq!(sender.send(audio, &[1, 2, 3, 4], 0).unwrap(), 1);
        assert_eq!(receive_frame(&receiver, &cipher, 1), [1, 2, 3, 4]);
    }
}
