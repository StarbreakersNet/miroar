//! Miroar protocol, shared by the Windows server and the client.
//!
//! No dependency on any system or UI: only types, their wire encoding,
//! and the rules both sides apply the same way (format negotiation,
//! splitting and FEC, encryption, pairing, control messages).

pub mod audio;
pub mod capabilities;
pub mod control;
pub mod crop;
pub mod crypto;
pub mod desktop_tuning;
pub mod discovery;
pub mod fec;
pub mod handshake;
pub mod layout;
pub mod logs;
pub mod network;
pub mod packet;
pub mod pairing;
pub mod video;

use std::time::{SystemTime, UNIX_EPOCH};

/// Control channel TCP port; video and audio arrive over UDP on a port chosen by the client.
pub const DEFAULT_PORT: u16 = 47300;

/// Protocol version: a client and a server of different versions refuse to talk.
pub const PROTOCOL_VERSION: u8 = 5;

/// Microseconds since the Unix epoch, the machine's wall clock.
pub fn now_us() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_micros() as u64)
}
