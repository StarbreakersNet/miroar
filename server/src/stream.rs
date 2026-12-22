//! Stream sending: video and audio loops, splitting with FEC, encryption, UDP.

use std::io;
use std::net::{SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use miroar_protocol::audio::encode_pcm;
use miroar_protocol::control::HostStats;
use miroar_protocol::crypto::PacketCipher;
use miroar_protocol::desktop_tuning::DesktopTuning;
use miroar_protocol::fec::{FecEncoder, FrameInfo, MAX_DATAGRAM_LEN};
use miroar_protocol::now_us;
use miroar_protocol::packet::PacketKind;
use quinn_udp::{Transmit, UdpSocketState};

use crate::media::{AudioStream, MediaError, VideoStream};
use crate::network;
use crate::recovery::{self, RecoveryPlanner};
use crate::side_bars::{CropWatch, ScanPace};

/// Longest wait for a frame or an audio packet before checking for a stop again.
const POLL: Duration = Duration::from_millis(100);
const NETWORK_REPORT_INTERVAL: Duration = Duration::from_secs(10);
/// An audio packet normally leaves 10 to 15 ms after capture: the system's block, then the send.
const LATE_AUDIO: Duration = Duration::from_millis(30);

pub struct PacketSender {
    cipher: PacketCipher,
    fec: FecEncoder,
    datagram: Vec<u8>,
    previous: Vec<u8>,
    batch: DatagramBatch,
}

impl PacketSender {
    pub fn new(socket: UdpSocket, peer: SocketAddr, cipher: PacketCipher) -> Self {
        enlarge_send_buffer(&socket);
        let batch = DatagramBatch::new(socket, peer);
        Self {
            cipher,
            fec: FecEncoder::default(),
            datagram: Vec::with_capacity(MAX_DATAGRAM_LEN),
            previous: Vec::with_capacity(MAX_DATAGRAM_LEN),
            batch,
        }
    }

    /// Sends a frame (or an audio packet); returns the number of datagrams.
    pub fn send(&mut self, frame: FrameInfo, data: &[u8], parity_percent: u8) -> io::Result<usize> {
        let encoded = self.fec.encode(frame, data, parity_percent).map_err(io::Error::other)?;
        for (header, shard) in encoded.shards() {
            self.cipher.seal_datagram(&header, shard, &mut self.datagram);
            self.batch.push(&self.datagram)?;
        }
        self.batch.flush()?;
        Ok(encoded.len())
    }

    /// Sends a packet of one datagram right after a copy of the previous one: a lost
    /// packet arrives one packet later, in order, and the client ignores the copies it
    /// already has. The copy is the same ciphertext under the same nonce, like a
    /// duplicate made by the network.
    pub fn send_after_previous(&mut self, frame: FrameInfo, data: &[u8]) -> io::Result<()> {
        let encoded = self.fec.encode(frame, data, 0).map_err(io::Error::other)?;
        let mut shards = encoded.shards();
        let (Some((header, shard)), None) = (shards.next(), shards.next()) else {
            return Err(io::Error::other(format!("packet of {} bytes needs several datagrams", data.len())));
        };
        if !self.previous.is_empty() {
            self.batch.push(&self.previous)?;
        }
        self.cipher.seal_datagram(&header, shard, &mut self.datagram);
        self.batch.push(&self.datagram)?;
        self.batch.flush()?;
        self.previous.clone_from(&self.datagram);
        Ok(())
    }
}

/// A batched send stays under 64 KB, the systems' UDP segmentation limit.
const MAX_BATCH_DATAGRAMS: usize = u16::MAX as usize / MAX_DATAGRAM_LEN;

/// Datagrams of the same size handed to the system in a single call, which splits them itself
/// (UDP segmentation): at 500 Mbit/s, tens of thousands fewer calls per second.
/// Without this segmentation, one call per datagram.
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

/// A 500 Mbit/s frame at 165 fps is close to 400 KB: it must fit at once in the system queue.
const SEND_BUFFER: usize = 4 * 1024 * 1024;

fn enlarge_send_buffer(socket: &UdpSocket) {
    if let Err(error) = socket2::SockRef::from(socket).set_send_buffer_size(SEND_BUFFER) {
        log::warn!("UDP send buffer enlargement refused ({error}), using default size");
    }
}

/// What the loops report to the session: an error stops the stream.
pub type ErrorHandler = Arc<dyn Fn(MediaError) + Send + Sync>;

/// Host report, once per second.
pub type StatsHandler = Box<dyn Fn(HostStats) + Send>;

const STATS_INTERVAL: Duration = Duration::from_secs(1);

/// Encoded frames waiting to be sent: beyond that, encoding waits for the network. Dropping an
/// encoded frame would break the following ones, which use it as a reference.
const SEND_QUEUE: usize = 2;

/// Host measurements over a one-second window.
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

    /// The report for the elapsed window; starts over.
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

/// A send loop, stopped when dropped.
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

/// A frame that left: its buffer goes back to encoding, with the send duration.
struct Sent {
    data: Vec<u8>,
    send_time: Duration,
}

/// How the client hides the desktop; `None` when it shows it.
#[derive(Clone, Default)]
pub struct HiddenDesktop(Arc<Mutex<Option<DesktopTuning>>>);

impl HiddenDesktop {
    pub fn set(&self, is_hidden: bool, tuning: Option<DesktopTuning>) {
        *self.lock() = is_hidden.then(|| tuning.unwrap_or_default().within_bounds());
    }

    fn get(&self) -> Option<DesktopTuning> {
        *self.lock()
    }

    fn lock(&self) -> MutexGuard<'_, Option<DesktopTuning>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// What the client can change while the stream plays.
pub struct ViewRequests {
    /// `None` when the client or the host cannot hide the side bars.
    pub crop: Option<Arc<CropWatch>>,
    pub hidden_desktop: HiddenDesktop,
}

/// Two threads: encoding of the next frame moves on while the previous one is sent.
pub fn spawn_video(
    stream: Box<dyn VideoStream>,
    sender: PacketSender,
    parity_percent: u8,
    recovery: Arc<Mutex<RecoveryPlanner>>,
    requests: ViewRequests,
    on_error: ErrorHandler,
    on_stats: StatsHandler,
) -> Vec<Worker> {
    let (outgoing_tx, outgoing_rx) = mpsc::sync_channel(SEND_QUEUE);
    let (sent_tx, sent_rx) = mpsc::channel();
    let encoder = Worker::spawn("miroar-video", move |stop| {
        let loop_state = EncodeLoop { stream, recovery, requests, on_error, on_stats, outgoing_tx, sent_rx };
        loop_state.run(&stop);
    });
    let sending =
        Worker::spawn("miroar-send", move |stop| send_loop(sender, parity_percent, &outgoing_rx, &sent_tx, &stop));
    vec![encoder, sending]
}

struct EncodeLoop {
    stream: Box<dyn VideoStream>,
    recovery: Arc<Mutex<RecoveryPlanner>>,
    requests: ViewRequests,
    on_error: ErrorHandler,
    on_stats: StatsHandler,
    outgoing_tx: SyncSender<Outgoing>,
    sent_rx: Receiver<Sent>,
}

impl EncodeLoop {
    fn run(mut self, stop: &AtomicBool) {
        let can_invalidate = self.stream.can_invalidate_frames();
        let mut window = HostWindow::new(Instant::now());
        let mut buffers: Vec<Vec<u8>> = Vec::new();
        let mut scan_pace = ScanPace::Slow;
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
            if let Some(crop) = &self.requests.crop {
                scan_pace = crop.observe(self.stream.scan_sides(scan_pace), now);
            }
            self.stream.hide_desktop(self.requests.hidden_desktop.get());
            let asked = recovery::lock(&self.recovery).next(can_invalidate);
            let frame = match self.stream.next_frame(POLL, asked) {
                Ok(Some(frame)) => frame,
                Ok(None) => continue,
                Err(error) => return (self.on_error)(error),
            };
            let encode_us = now_us().saturating_sub(frame.capture_time_us);
            window.record_encoded(encode_us, frame.qp);
            let mut data = buffers.pop().unwrap_or_default();
            data.clear();
            if let Some(layout) = frame.layout {
                layout.write_to(&mut data);
            }
            data.extend_from_slice(frame.data);
            let mut planner = recovery::lock(&self.recovery);
            let info = FrameInfo {
                kind: PacketKind::Video,
                frame_index: planner.next_index(),
                capture_time_us: frame.capture_time_us,
                is_keyframe: frame.is_keyframe,
                is_recovery: frame.is_recovery,
                has_layout: frame.layout.is_some(),
            };
            planner.sent(asked, frame.is_keyframe, frame.is_recovery);
            drop(planner);
            if self.outgoing_tx.send(Outgoing { info, data }).is_err() {
                return;
            }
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

/// Logs the interface the stream leaves through, then every [`NETWORK_REPORT_INTERVAL`]
/// the datagrams it discarded, if any.
pub fn spawn_network_report(peer: SocketAddr) -> Worker {
    Worker::spawn("miroar-network", move |stop| {
        let Some(mut last) = network::interface_toward(peer.ip()) else {
            return;
        };
        log::info!("Sending through \"{}\", link at {} Mbit/s", last.name, last.link_mbps);
        let mut since = Instant::now();
        while !stop.load(Ordering::Relaxed) {
            thread::sleep(POLL);
            if since.elapsed() >= NETWORK_REPORT_INTERVAL {
                since = Instant::now();
                if let Some(current) = network::interface_toward(peer.ip()) {
                    let discards = current.out_discards.saturating_sub(last.out_discards);
                    let errors = current.out_errors.saturating_sub(last.out_errors);
                    if discards > 0 || errors > 0 {
                        log::warn!(
                            "Network interface \"{}\" discarded {discards} and failed {errors} outgoing packets over the last {}s",
                            current.name,
                            NETWORK_REPORT_INTERVAL.as_secs()
                        );
                    }
                    last = current;
                }
            }
        }
    })
}

pub fn spawn_audio(mut stream: Box<dyn AudioStream>, mut sender: PacketSender, on_error: ErrorHandler) -> Worker {
    Worker::spawn("miroar-audio", move |stop| {
        #[cfg(windows)]
        let _priority = crate::windows::priority::ProAudioPriority::enter("send");
        let (mut samples, mut bytes) = (Vec::new(), Vec::new());
        let mut sequence = 0u32;
        let mut delays = AudioDelayReport::new(Instant::now());
        while !stop.load(Ordering::Relaxed) {
            let capture_time_us = match stream.next_packet(&mut samples, POLL) {
                Ok(Some(time)) => time,
                Ok(None) => continue,
                Err(error) => return on_error(error),
            };
            encode_pcm(&samples, &mut bytes);
            let info = FrameInfo {
                kind: PacketKind::Audio,
                frame_index: sequence,
                capture_time_us,
                is_keyframe: false,
                is_recovery: false,
                has_layout: false,
            };
            if let Err(error) = sender.send_after_previous(info, &bytes) {
                log::warn!("Cannot send audio: {error}");
            }
            delays.record(Instant::now(), now_us().saturating_sub(capture_time_us));
            sequence = sequence.wrapping_add(1);
        }
    })
}

/// Logs, at most once per [`NETWORK_REPORT_INTERVAL`], the audio packets that left late.
struct AudioDelayReport {
    since: Instant,
    late: u32,
    longest_us: u64,
}

impl AudioDelayReport {
    fn new(now: Instant) -> Self {
        Self { since: now, late: 0, longest_us: 0 }
    }

    fn record(&mut self, now: Instant, delay_us: u64) {
        if Duration::from_micros(delay_us) >= LATE_AUDIO {
            self.late += 1;
        }
        self.longest_us = self.longest_us.max(delay_us);
        if now.duration_since(self.since) >= NETWORK_REPORT_INTERVAL {
            if self.late > 0 {
                log::warn!(
                    "{} audio packets left the host late over the last {}s, up to {:.1} ms after capture",
                    self.late,
                    NETWORK_REPORT_INTERVAL.as_secs(),
                    self.longest_us as f64 / 1000.0
                );
            }
            *self = Self::new(now);
        }
    }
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
        complete.expect("rebuilt frame").data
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
        let frame = FrameInfo {
            kind: PacketKind::Video,
            frame_index: 3,
            capture_time_us: 99,
            is_keyframe: true,
            is_recovery: false,
            has_layout: false,
        };
        let sent = sender.send(frame, &data, 25).unwrap();
        assert_eq!(sent, 6);
        assert_eq!(receive_frame(&receiver, &cipher, sent), data);
    }

    #[test]
    fn frames_larger_than_one_batch_arrive_whole() {
        let cipher = PacketCipher::new(&[5; 32]);
        let (receiver, mut sender) = loopback(&cipher);

        let data: Vec<u8> = (0..400_000u32).map(|value| (value * 7) as u8).collect();
        let frame = FrameInfo {
            kind: PacketKind::Video,
            frame_index: 1,
            capture_time_us: 5,
            is_keyframe: false,
            is_recovery: false,
            has_layout: false,
        };
        let sent = sender.send(frame, &data, 10).unwrap();
        assert!(sent > 2 * MAX_BATCH_DATAGRAMS);
        assert_eq!(receive_frame(&receiver, &cipher, sent), data);

        let audio = FrameInfo {
            kind: PacketKind::Audio,
            frame_index: 0,
            capture_time_us: 6,
            is_keyframe: false,
            is_recovery: false,
            has_layout: false,
        };
        assert_eq!(sender.send(audio, &[1, 2, 3, 4], 0).unwrap(), 1);
        assert_eq!(receive_frame(&receiver, &cipher, 1), [1, 2, 3, 4]);
    }

    #[test]
    fn audio_packets_repeat_the_previous_one_first() {
        let cipher = PacketCipher::new(&[6; 32]);
        let (receiver, mut sender) = loopback(&cipher);
        for index in 0..3u32 {
            let info = FrameInfo {
                kind: PacketKind::Audio,
                frame_index: index,
                capture_time_us: 0,
                is_keyframe: false,
                is_recovery: false,
                has_layout: false,
            };
            sender.send_after_previous(info, &[index as u8; 960]).unwrap();
        }
        let mut buffer = [0u8; MAX_DATAGRAM_LEN];
        let received: Vec<(u32, u8)> = (0..5)
            .map(|_| {
                let len = receiver.recv(&mut buffer).unwrap();
                let (header, payload) = cipher.open_datagram(&mut buffer[..len]).unwrap();
                (header.frame_index, payload[0])
            })
            .collect();
        assert_eq!(received, [(0, 0), (0, 0), (1, 1), (1, 1), (2, 2)]);
    }
}
