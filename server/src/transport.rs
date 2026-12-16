//! Envoi des images encodées au client, en datagrammes UDP.

use std::io;
use std::net::{SocketAddr, UdpSocket};

use miroar_protocol::fragment::{FrameInfo, MAX_DATAGRAM_LEN, MAX_PAYLOAD_LEN, fragments};

pub struct VideoSender {
    socket: UdpSocket,
    peer: SocketAddr,
    buffer: Vec<u8>,
}

impl VideoSender {
    pub fn new(socket: UdpSocket, peer: SocketAddr) -> Self {
        Self { socket, peer, buffer: Vec::with_capacity(MAX_DATAGRAM_LEN) }
    }

    /// Envoie une image et renvoie le nombre de datagrammes.
    pub fn send_frame(&mut self, frame: FrameInfo, data: &[u8]) -> io::Result<usize> {
        let parts = fragments(frame, data, MAX_PAYLOAD_LEN).map_err(io::Error::other)?;
        let mut sent = 0;
        for (header, payload) in parts {
            self.buffer.clear();
            header.write_to(&mut self.buffer);
            self.buffer.extend_from_slice(payload);
            self.socket.send_to(&self.buffer, self.peer)?;
            sent += 1;
        }
        Ok(sent)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use miroar_protocol::packet::PacketHeader;

    use super::*;

    #[test]
    fn sends_fragments_over_loopback() {
        let receiver = UdpSocket::bind("127.0.0.1:0").unwrap();
        receiver.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        let mut sender = VideoSender::new(socket, receiver.local_addr().unwrap());

        let data = vec![7u8; MAX_PAYLOAD_LEN + 10];
        let frame = FrameInfo { frame_index: 3, capture_time_us: 99, is_keyframe: true };
        assert_eq!(sender.send_frame(frame, &data).unwrap(), 2);

        let mut buffer = [0u8; MAX_DATAGRAM_LEN];
        let mut received = 0;
        for _ in 0..2 {
            let len = receiver.recv(&mut buffer).unwrap();
            let (header, payload) = PacketHeader::parse(&buffer[..len]).unwrap();
            assert_eq!((header.frame_index, header.fragment_count), (3, 2));
            received += payload.len();
        }
        assert_eq!(received, data.len());
    }
}
