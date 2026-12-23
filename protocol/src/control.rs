//! Control channel (TCP): length-prefixed JSON messages, encrypted after the handshake.

use std::io::{self, Read, Write};
use std::net::TcpStream;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::audio::AudioFormat;
use crate::capabilities::DecoderCapabilities;
use crate::crop::{Crop, CropRequest};
use crate::crypto::{Key, MessageCipher};
use crate::desktop_tuning::DesktopTuning;
use crate::logs::{LogPage, LogQuery};
use crate::video::{EncoderInfo, FormatLimit, HostDisplay, SourceColor, VideoFormat};

pub const MAX_MESSAGE_LEN: usize = 64 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamRequest {
    pub format: VideoFormat,
    pub capabilities: DecoderCapabilities,
    /// The client's UDP port to send video and audio to.
    pub udp_port: u16,
    pub audio: bool,
    /// Percentage of parity shards (FEC).
    pub parity_percent: u8,
    /// [`HostDisplay::id`] of the display to capture; the host's default one when absent or unplugged.
    #[serde(default)]
    pub display: Option<String>,
    /// Absent from a client that does not read [`ServerMessage::Crop`].
    #[serde(default)]
    pub crop: Option<CropRequest>,
    /// See [`ClientMessage::HideDesktop`]. Absent from a client that does not read a frame's layout.
    #[serde(default)]
    pub hides_desktop: Option<bool>,
    /// Absent from an older client, like [`ClientMessage::HideDesktop`]'s.
    #[serde(default)]
    pub desktop_tuning: Option<DesktopTuning>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ClientMessage {
    #[serde(rename_all = "camelCase")]
    Hello {
        protocol_version: u8,
        client_id: String,
        client_name: String,
        /// Understands [`ServerMessage::HostUpdate`]: older clients would end the session on it.
        #[serde(default)]
        can_follow_host_update: bool,
    },
    /// Asks the server to show a PIN code.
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
    /// Frames from `first` on never reached the decoder; `last` is the newest one seen. Sent only
    /// when [`ServerMessage::StreamStarted`] has `can_invalidate_frames`; answered by a recovery frame.
    FramesLost {
        first: u32,
        last: u32,
    },
    #[serde(rename_all = "camelCase")]
    Ping {
        client_time_us: u64,
    },
    /// Reads the host's logs for the client's Logs page; answered by [`ServerMessage::Logs`].
    ReadLogs {
        query: LogQuery,
    },
    /// Sent only to a host that sent [`ServerMessage::HostUpdate`]: older hosts end the session on it.
    CheckHostUpdate,
    /// Installs the host's ready version: the host then restarts, and the session ends.
    InstallHostUpdate,
    /// The host moves to this update channel and looks for its version. Sent only when
    /// [`HostUpdate::channel`] is known.
    FollowChannel {
        channel: String,
    },
    /// Sent only when [`ServerMessage::StreamStarted`] has `can_crop`.
    Crop {
        request: CropRequest,
    },
    /// Whether each frame comes with the [`Layout`](crate::layout::Layout) of the host's windows, for the
    /// client to hide what is behind them. Sent only when [`ServerMessage::StreamStarted`] has
    /// `can_hide_desktop`.
    #[serde(rename_all = "camelCase")]
    HideDesktop {
        is_hidden: bool,
        #[serde(default)]
        tuning: Option<DesktopTuning>,
    },
    Stop,
    /// A message of a newer client.
    #[serde(other)]
    Unknown,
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
        /// Absent when the server cannot read the display state (test pattern).
        color: Option<SourceColor>,
        displays: Vec<HostDisplay>,
        /// [`HostDisplay::id`] of the captured display.
        display: Option<String>,
        #[serde(default)]
        encoder: Option<EncoderInfo>,
        /// What was lowered in the requested format, and why.
        #[serde(default)]
        limits: Vec<FormatLimit>,
        /// The encoder repairs a loss without a keyframe: see [`ClientMessage::FramesLost`].
        #[serde(default)]
        can_invalidate_frames: bool,
        /// The host watches the black side bars: see [`ServerMessage::Crop`].
        #[serde(default)]
        can_crop: bool,
        /// The host tells where its windows are: see [`ClientMessage::HideDesktop`].
        #[serde(default)]
        can_hide_desktop: bool,
    },
    /// Once per second during the stream.
    HostStats(HostStats),
    #[serde(rename_all = "camelCase")]
    Pong {
        client_time_us: u64,
        server_time_us: u64,
    },
    Logs {
        page: LogPage,
    },
    /// The host's own update, after `StreamStarted` and at each change; only to a client whose
    /// `Hello` has `can_follow_host_update`.
    HostUpdate {
        update: HostUpdate,
    },
    /// At each change, from the whole picture on; only to a client whose request has `crop`.
    Crop {
        crop: Crop,
    },
    #[serde(rename_all = "camelCase")]
    Error {
        kind: ErrorKind,
        /// With [`ErrorKind::VersionMismatch`]: tells which side is behind.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        protocol_version: Option<u8>,
    },
    /// A message of a newer host.
    #[serde(other)]
    Unknown,
}

impl ServerMessage {
    pub fn error(kind: ErrorKind) -> Self {
        Self::Error { kind, protocol_version: None }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HostUpdate {
    /// The host's running version.
    pub current: String,
    pub state: HostUpdateState,
    /// `stable`, `beta` or `alpha`; absent for a host without channels.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum HostUpdateState {
    Idle,
    Checking,
    UpToDate,
    /// To install by hand on the host: no archive for it, or its download failed.
    Available {
        version: String,
    },
    Downloading {
        version: String,
        percent: u8,
    },
    /// Downloaded and verified: [`ClientMessage::InstallHostUpdate`] installs it.
    Ready {
        version: String,
    },
    Installing {
        version: String,
    },
    /// `kind`: the host updater's error code, which the client translates.
    Failed {
        kind: String,
    },
    /// A state of a newer host.
    #[serde(other)]
    Unknown,
}

impl HostUpdateState {
    /// The newer version this state is about.
    pub fn version(&self) -> Option<&str> {
        match self {
            Self::Available { version }
            | Self::Downloading { version, .. }
            | Self::Ready { version }
            | Self::Installing { version } => Some(version),
            _ => None,
        }
    }
}

/// The host, step by step, over the last second: shows where the frame rate is lost.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HostStats {
    /// Frames composed by Windows on the captured display: the game's pace, capped by the display.
    /// Absent when the source does not know it (test pattern).
    pub screen_fps: Option<u16>,
    pub encoded_fps: u16,
    /// From the image shown on the host to the encoded frame (capture, conversion, copy, NVENC),
    /// average and maximum.
    pub encode_us: u32,
    pub encode_us_max: u32,
    /// Splitting, FEC, encryption and UDP send of one frame, on average.
    pub send_us: u32,
    /// Encoder QP, average and maximum: lower is more faithful.
    pub qp_average: Option<u16>,
    pub qp_max: Option<u16>,
    /// Windows granted Miroar high GPU priority, ahead of the game.
    pub has_gpu_priority: bool,
}

/// Errors announced to the other side; the client translates them for the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ErrorKind {
    VersionMismatch,
    /// Never sent, like `ClientTooOld`: a `VersionMismatch` once the client knows which side is behind.
    HostTooOld,
    ClientTooOld,
    NotPaired,
    WrongPin,
    /// Too many wrong codes in a row, or another pairing in progress.
    PairingLocked,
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

/// The whole channel, during the handshake; [`Channel::split`] then splits it into two halves.
pub struct Channel<S> {
    reader: ChannelReader<S>,
    writer: ChannelWriter<S>,
}

impl<S: Read + Write> Channel<S> {
    /// `stream` and `other` are two handles to the same stream (for example `TcpStream::try_clone`).
    pub fn new(stream: S, other: S) -> Self {
        Self { reader: ChannelReader { stream, cipher: None }, writer: ChannelWriter { stream: other, cipher: None } }
    }

    pub fn send<T: Serialize>(&mut self, message: &T) -> io::Result<()> {
        self.writer.send(message)
    }

    pub fn recv<T: DeserializeOwned>(&mut self) -> io::Result<T> {
        self.reader.recv()
    }

    /// Encrypts the rest of the exchange.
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
    use crate::video::{BitDepth, ChromaSampling, Resolution};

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
        server.send(&ServerMessage::error(ErrorKind::Busy)).unwrap();
        assert_eq!(client.recv::<ServerMessage>().unwrap(), ServerMessage::error(ErrorKind::Busy));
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
        let json = serde_json::to_string(&ClientMessage::FramesLost { first: 3, last: 7 }).unwrap();
        assert_eq!(json, r#"{"type":"framesLost","first":3,"last":7}"#);
    }

    #[test]
    fn a_host_has_only_the_abilities_it_tells() {
        let started = ServerMessage::StreamStarted {
            format: VideoFormat::default(),
            parity_percent: 10,
            audio: None,
            color: None,
            displays: Vec::new(),
            display: None,
            encoder: None,
            limits: Vec::new(),
            can_invalidate_frames: true,
            can_crop: true,
            can_hide_desktop: true,
        };
        let mut json = serde_json::to_value(&started).unwrap();
        for ability in ["canInvalidateFrames", "canCrop", "canHideDesktop"] {
            assert_eq!(json.as_object_mut().unwrap().remove(ability), Some(true.into()));
        }
        let older = serde_json::from_value::<ServerMessage>(json).unwrap();
        assert!(matches!(
            older,
            ServerMessage::StreamStarted { can_invalidate_frames: false, can_crop: false, can_hide_desktop: false, .. }
        ));
    }

    #[test]
    fn an_older_client_reads_no_crop_and_no_layout() {
        let request = StreamRequest {
            format: VideoFormat::default(),
            capabilities: DecoderCapabilities {
                max_resolution: Resolution::UHD,
                max_fps: 120,
                max_pixel_rate: u64::MAX,
                max_chroma: ChromaSampling::Yuv444,
                max_bit_depth: BitDepth::Ten,
                hdr: true,
            },
            udp_port: 5000,
            audio: true,
            parity_percent: 10,
            display: None,
            crop: Some(CropRequest { is_automatic: true, side: None }),
            hides_desktop: Some(true),
            desktop_tuning: Some(DesktopTuning::default()),
        };
        let mut json = serde_json::to_value(&request).unwrap();
        for field in ["crop", "hidesDesktop", "desktopTuning"] {
            assert!(json.as_object_mut().unwrap().remove(field).is_some());
        }
        let older = serde_json::from_value::<StreamRequest>(json).unwrap();
        assert_eq!((older.crop, older.hides_desktop, older.desktop_tuning), (None, None, None));
        let message = serde_json::from_str::<ClientMessage>(r#"{"type":"hideDesktop","isHidden":true}"#).unwrap();
        assert_eq!(message, ClientMessage::HideDesktop { is_hidden: true, tuning: None });
    }

    #[test]
    fn an_older_client_follows_no_host_update() {
        let json = r#"{"type":"hello","protocolVersion":5,"clientId":"a","clientName":"b"}"#;
        let hello = serde_json::from_str::<ClientMessage>(json).unwrap();
        assert!(matches!(hello, ClientMessage::Hello { can_follow_host_update: false, .. }));
    }

    #[test]
    fn messages_of_a_newer_side_are_recognized_as_unknown() {
        let message = serde_json::from_str::<ServerMessage>(r#"{"type":"somethingNew","value":1}"#).unwrap();
        assert_eq!(message, ServerMessage::Unknown);
        let message = serde_json::from_str::<ClientMessage>(r#"{"type":"somethingNew"}"#).unwrap();
        assert_eq!(message, ClientMessage::Unknown);
        let state = serde_json::from_str::<HostUpdateState>(r#"{"state":"paused","version":"9.0.0"}"#).unwrap();
        assert_eq!(state, HostUpdateState::Unknown);
    }

    #[test]
    fn host_update_is_tagged_json() {
        let update = HostUpdate {
            current: "0.3.1".into(),
            state: HostUpdateState::Ready { version: "0.4.0".into() },
            channel: None,
        };
        let json = serde_json::to_string(&ServerMessage::HostUpdate { update: update.clone() }).unwrap();
        assert_eq!(
            json,
            r#"{"type":"hostUpdate","update":{"current":"0.3.1","state":{"state":"ready","version":"0.4.0"}}}"#
        );
        assert_eq!(serde_json::from_str::<ServerMessage>(&json).unwrap(), ServerMessage::HostUpdate { update });
    }

    #[test]
    fn host_stats_travel_flat_in_their_message() {
        let stats = HostStats { screen_fps: Some(165), encoded_fps: 164, qp_average: Some(14), ..HostStats::default() };
        let json = serde_json::to_string(&ServerMessage::HostStats(stats)).unwrap();
        assert!(json.starts_with(r#"{"type":"hostStats","screenFps":165,"encodedFps":164,"#), "{json}");
        assert_eq!(serde_json::from_str::<ServerMessage>(&json).unwrap(), ServerMessage::HostStats(stats));
    }
}
