//! Canal de contrôle (TCP) : messages JSON préfixés de leur longueur, chiffrés après la poignée de main.

use std::io::{self, Read, Write};
use std::net::TcpStream;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::audio::AudioFormat;
use crate::capabilities::DecoderCapabilities;
use crate::crypto::{Key, MessageCipher};
use crate::logs::{LogPage, LogQuery};
use crate::video::{SourceColor, VideoFormat};

pub const MAX_MESSAGE_LEN: usize = 64 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamRequest {
    pub format: VideoFormat,
    pub capabilities: DecoderCapabilities,
    /// Port UDP du client où envoyer la vidéo et le son.
    pub udp_port: u16,
    pub audio: bool,
    /// Pourcentage de fragments de parité (FEC).
    pub parity_percent: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ClientMessage {
    #[serde(rename_all = "camelCase")]
    Hello {
        protocol_version: u8,
        client_id: String,
        client_name: String,
    },
    /// Demande au serveur d'afficher un code PIN.
    PairRequest,
    PairStart {
        spake: Vec<u8>,
    },
    PairConfirm {
        proof: Vec<u8>,
    },
    Auth {
        nonce: Vec<u8>,
    },
    AuthProof {
        proof: Vec<u8>,
    },
    StartStream {
        request: StreamRequest,
    },
    RequestKeyframe,
    #[serde(rename_all = "camelCase")]
    Ping {
        client_time_us: u64,
    },
    /// Reads the host's logs for the client's Logs page; answered by [`ServerMessage::Logs`].
    ReadLogs {
        query: LogQuery,
    },
    Stop,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ServerMessage {
    #[serde(rename_all = "camelCase")]
    Hello {
        protocol_version: u8,
        server_id: String,
        server_name: String,
        is_paired: bool,
    },
    PairPinShown,
    PairChallenge {
        spake: Vec<u8>,
    },
    #[serde(rename_all = "camelCase")]
    PairResult {
        proof: Vec<u8>,
        sealed_secret: Vec<u8>,
    },
    AuthChallenge {
        nonce: Vec<u8>,
        proof: Vec<u8>,
    },
    AuthOk,
    #[serde(rename_all = "camelCase")]
    StreamStarted {
        format: VideoFormat,
        parity_percent: u8,
        audio: Option<AudioFormat>,
        /// Absent si le serveur ne sait pas lire l'état de l'écran (mire de test).
        color: Option<SourceColor>,
    },
    /// Une fois par seconde pendant le flux.
    HostStats(HostStats),
    #[serde(rename_all = "camelCase")]
    Pong {
        client_time_us: u64,
        server_time_us: u64,
    },
    Logs {
        page: LogPage,
    },
    Error {
        kind: ErrorKind,
    },
}

/// L'hôte, étape par étape, sur la dernière seconde : de quoi voir où la cadence se perd.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HostStats {
    /// Images composées par Windows sur l'écran capturé : le rythme du jeu, plafonné par l'écran.
    /// Absent si la source ne le sait pas (mire de test).
    pub screen_fps: Option<u16>,
    pub encoded_fps: u16,
    /// De l'image capturée à l'image encodée (conversion, copie, NVENC), moyenne et maximum.
    pub encode_us: u32,
    pub encode_us_max: u32,
    /// Découpage, FEC, chiffrement et envoi UDP d'une image, en moyenne.
    pub send_us: u32,
    /// QP de l'encodeur, moyen et maximal : plus bas, plus fidèle.
    pub qp_average: Option<u16>,
    pub qp_max: Option<u16>,
    /// Windows a accordé à Miroar la priorité GPU haute, devant le jeu.
    pub has_gpu_priority: bool,
}

/// Erreurs annoncées à l'autre côté ; le client les traduit pour l'utilisateur.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ErrorKind {
    VersionMismatch,
    NotPaired,
    WrongPin,
    AuthFailed,
    Busy,
    CaptureFailed,
    EncoderFailed,
    StreamEnded,
}

fn invalid(error: impl std::error::Error + Send + Sync + 'static) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, error)
}

fn read_frame(reader: &mut impl Read) -> io::Result<Vec<u8>> {
    let mut len = [0u8; 4];
    reader.read_exact(&mut len)?;
    let len = u32::from_be_bytes(len) as usize;
    if len > MAX_MESSAGE_LEN {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "control message too long"));
    }
    let mut body = vec![0u8; len];
    reader.read_exact(&mut body)?;
    Ok(body)
}

fn write_frame(writer: &mut impl Write, body: &[u8]) -> io::Result<()> {
    let len = u32::try_from(body.len()).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
    let mut frame = Vec::with_capacity(4 + body.len());
    frame.extend_from_slice(&len.to_be_bytes());
    frame.extend_from_slice(body);
    writer.write_all(&frame)?;
    writer.flush()
}

/// Sens lecture du canal.
pub struct ChannelReader<S> {
    stream: S,
    cipher: Option<MessageCipher>,
}

impl<S: Read> ChannelReader<S> {
    pub fn recv<T: DeserializeOwned>(&mut self) -> io::Result<T> {
        let mut body = read_frame(&mut self.stream)?;
        if let Some(cipher) = &mut self.cipher {
            cipher.open(&mut body).map_err(invalid)?;
        }
        serde_json::from_slice(&body).map_err(invalid)
    }
}

/// Sens écriture du canal.
pub struct ChannelWriter<S> {
    stream: S,
    cipher: Option<MessageCipher>,
}

impl<S: Write> ChannelWriter<S> {
    pub fn send<T: Serialize>(&mut self, message: &T) -> io::Result<()> {
        let mut body = serde_json::to_vec(message).map_err(invalid)?;
        if let Some(cipher) = &mut self.cipher {
            cipher.seal(&mut body);
        }
        write_frame(&mut self.stream, &body)
    }
}

/// Le canal entier, pendant la poignée de main ; [`Channel::split`] le sépare ensuite en deux sens.
pub struct Channel<S> {
    reader: ChannelReader<S>,
    writer: ChannelWriter<S>,
}

impl<S: Read + Write> Channel<S> {
    /// `stream` et `other` sont deux poignées du même flux (par exemple `TcpStream::try_clone`).
    pub fn new(stream: S, other: S) -> Self {
        Self { reader: ChannelReader { stream, cipher: None }, writer: ChannelWriter { stream: other, cipher: None } }
    }

    pub fn send<T: Serialize>(&mut self, message: &T) -> io::Result<()> {
        self.writer.send(message)
    }

    pub fn recv<T: DeserializeOwned>(&mut self) -> io::Result<T> {
        self.reader.recv()
    }

    /// Chiffre la suite des échanges.
    pub fn secure(&mut self, send_key: &Key, recv_key: &Key) {
        self.writer.cipher = Some(MessageCipher::new(send_key));
        self.reader.cipher = Some(MessageCipher::new(recv_key));
    }

    pub fn split(self) -> (ChannelReader<S>, ChannelWriter<S>) {
        (self.reader, self.writer)
    }
}

impl Channel<TcpStream> {
    pub fn from_tcp(stream: TcpStream) -> io::Result<Self> {
        stream.set_nodelay(true)?;
        let other = stream.try_clone()?;
        Ok(Self::new(stream, other))
    }
}

#[cfg(test)]
mod tests {
    use std::net::TcpListener;

    use super::*;

    fn pair() -> (Channel<TcpStream>, Channel<TcpStream>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (server, _) = listener.accept().unwrap();
        (Channel::from_tcp(client).unwrap(), Channel::from_tcp(server).unwrap())
    }

    #[test]
    fn exchanges_plain_then_encrypted_messages() {
        let (mut client, mut server) = pair();
        client.send(&ClientMessage::RequestKeyframe).unwrap();
        assert_eq!(server.recv::<ClientMessage>().unwrap(), ClientMessage::RequestKeyframe);

        client.secure(&[1; 32], &[2; 32]);
        server.secure(&[2; 32], &[1; 32]);
        client.send(&ClientMessage::Ping { client_time_us: 42 }).unwrap();
        assert_eq!(server.recv::<ClientMessage>().unwrap(), ClientMessage::Ping { client_time_us: 42 });
        server.send(&ServerMessage::Error { kind: ErrorKind::Busy }).unwrap();
        assert_eq!(client.recv::<ServerMessage>().unwrap(), ServerMessage::Error { kind: ErrorKind::Busy });
    }

    #[test]
    fn wrong_key_is_an_error() {
        let (mut client, mut server) = pair();
        client.secure(&[1; 32], &[2; 32]);
        server.secure(&[2; 32], &[3; 32]);
        client.send(&ClientMessage::Stop).unwrap();
        assert_eq!(server.recv::<ClientMessage>().unwrap_err().kind(), io::ErrorKind::InvalidData);
    }

    #[test]
    fn messages_are_tagged_json() {
        let json = serde_json::to_string(&ClientMessage::Ping { client_time_us: 1 }).unwrap();
        assert_eq!(json, r#"{"type":"ping","clientTimeUs":1}"#);
    }

    #[test]
    fn host_stats_travel_flat_in_their_message() {
        let stats = HostStats { screen_fps: Some(165), encoded_fps: 164, qp_average: Some(14), ..HostStats::default() };
        let json = serde_json::to_string(&ServerMessage::HostStats(stats)).unwrap();
        assert!(json.starts_with(r#"{"type":"hostStats","screenFps":165,"encodedFps":164,"#), "{json}");
        assert_eq!(serde_json::from_str::<ServerMessage>(&json).unwrap(), ServerMessage::HostStats(stats));
    }
}
