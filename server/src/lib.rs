//! Miroar server.
//!
//! [`control`] accepts one client at a time over TCP: handshake
//! (pairing, authentication), then stream start. [`media`] defines what
//! a system must provide (encoded frames, audio); [`stream`] sends it over UDP
//! with FEC and encryption. On Windows, capture (DXGI), encoding (NVENC)
//! and audio (WASAPI) are in [`windows`]; [`test_pattern`] provides a test pattern
//! everywhere, for tests and to try the pipeline without an NVIDIA GPU.
//! [`service`] runs it all for the app: listening, settings changed while running, status.

pub mod audio_packets;
pub mod check;
pub mod config;
pub mod control;
pub mod media;
pub mod service;
pub mod store;
pub mod stream;
pub mod test_pattern;
#[cfg(windows)]
pub mod windows;
