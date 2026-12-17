//! Envoi du flux : boucles vidéo et son, découpage avec FEC, chiffrement, UDP.

use std::io;
use std::net::{SocketAddr, UdpSocket};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use miroar_protocol::audio::encode_pcm;
use miroar_protocol::crypto::PacketCipher;
use miroar_protocol::fec::{FecEncoder, FrameInfo, MAX_DATAGRAM_LEN};
use miroar_protocol::packet::PacketKind;

use crate::media::{AudioStream, MediaError, VideoStream};

/// Attente maximale d'une image ou d'un paquet de son avant de revérifier l'arrêt.
const POLL: Duration = Duration::from_millis(100);

pub struct PacketSender {
    socket: UdpSocket,
    peer: SocketAddr,
    cipher: PacketCipher,
    fec: FecEncoder,
    datagram: Vec<u8>,
}

impl PacketSender {
    pub fn new(socket: UdpSocket, peer: SocketAddr, cipher: PacketCipher) -> Self {
        Self { socket, peer, cipher, fec: FecEncoder::default(), datagram: Vec::with_capacity(MAX_DATAGRAM_LEN) }
    }

    /// Envoie une image (ou un paquet de son) ; rend le nombre de datagrammes.
    pub fn send(&mut self, frame: FrameInfo, data: &[u8], parity_percent: u8) -> io::Result<usize> {
        let encoded = self.fec.encode(frame, data, parity_percent).map_err(io::Error::other)?;
        for (header, shard) in encoded.shards() {
            self.cipher.seal_datagram(&header, shard, &mut self.datagram);
            self.socket.send_to(&self.datagram, self.peer)?;
        }
        Ok(encoded.len())
    }
}

/// Ce que les boucles signalent à la session : une erreur arrête le flux.
pub type ErrorHandler = Arc<dyn Fn(MediaError) + Send + Sync>;

/// Une boucle d'envoi, arrêtée à la destruction.
pub struct Worker {
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl Worker {
    fn spawn(name: &str, run: impl FnOnce(Arc<AtomicBool>) + Send + 'static) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let handle = thread::Builder::new().name(name.to_owned()).spawn(move || run(flag)).expect("thread d'envoi");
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

pub fn spawn_video(
    mut stream: Box<dyn VideoStream>,
    mut sender: PacketSender,
    parity_percent: u8,
    keyframe_requested: Arc<AtomicBool>,
    on_error: ErrorHandler,
) -> Worker {
    Worker::spawn("miroar-video", move |stop| {
        let mut frame_index = 0u32;
        while !stop.load(Ordering::Relaxed) {
            let force_keyframe = keyframe_requested.swap(false, Ordering::Relaxed);
            let frame = match stream.next_frame(POLL, force_keyframe) {
                Ok(Some(frame)) => frame,
                Ok(None) => continue,
                Err(error) => return on_error(error),
            };
            let info = FrameInfo {
                kind: PacketKind::Video,
                frame_index,
                capture_time_us: frame.capture_time_us,
                is_keyframe: frame.is_keyframe,
            };
            if let Err(error) = sender.send(info, frame.data, parity_percent) {
                log::warn!("envoi de l'image {frame_index} : {error}");
            }
            frame_index = frame_index.wrapping_add(1);
        }
    })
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
                log::warn!("envoi du son : {error}");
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
    fn sends_encrypted_shards_over_loopback() {
        let receiver = UdpSocket::bind("127.0.0.1:0").unwrap();
        receiver.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let cipher = PacketCipher::new(&[4; 32]);
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        let mut sender = PacketSender::new(socket, receiver.local_addr().unwrap(), cipher.clone());

        let data: Vec<u8> = (0..5000u32).map(|value| value as u8).collect();
        let frame = FrameInfo { kind: PacketKind::Video, frame_index: 3, capture_time_us: 99, is_keyframe: true };
        let sent = sender.send(frame, &data, 25).unwrap();
        assert_eq!(sent, 5);

        let mut assembler = FrameAssembler::default();
        let mut buffer = [0u8; MAX_DATAGRAM_LEN];
        let mut complete = None;
        for _ in 0..sent {
            let len = receiver.recv(&mut buffer).unwrap();
            let (header, payload) = cipher.open_datagram(&mut buffer[..len]).unwrap();
            complete = complete.or(assembler.push(&header, payload));
        }
        assert_eq!(complete.unwrap().data, data);
    }
}
