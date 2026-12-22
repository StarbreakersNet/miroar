//! Miroar server.
//!
//! [`control`] accepts one client at a time over TCP: handshake
//! (pairing, authentication), then stream start. [`media`] defines what
//! a system must provide (encoded frames, audio); [`stream`] sends it over UDP
//! with FEC and encryption. On Windows, capture (DXGI), encoding (NVENC, and
//! experimentally AMF and Quick Sync) and audio (WASAPI) are in [`windows`];
//! [`fallback`] lowers the format to what the GPU encodes; [`test_pattern`] provides
//! a test pattern everywhere, for tests and to try the pipeline without a GPU.
//! [`recovery`] repairs the client's picture after a loss; [`side_bars`] decides when the black bars of
//! a game are hidden; [`desktop_layout`] tells where the windows are, for a client that hides the desktop,
//! [`compose_delay`] at which moment to look at them, and [`surface_outline`] what the system's surfaces,
//! such as Start, draw of theirs.
//! [`service`] runs it all for the app: listening, settings changed while running, status;
//! [`discovery`] announces the host on the local network. On Windows, `windows::boot` starts it
//! with Windows, before any sign-in, with the command lines of [`boot_args`].

pub mod audio_packets;
pub mod boot_args;
pub mod check;
pub mod compose_delay;
pub mod config;
pub mod control;
pub mod desktop_layout;
pub mod discovery;
pub mod fallback;
pub mod media;
pub mod network;
pub mod recovery;
pub mod service;
pub mod side_bars;
pub mod store;
pub mod stream;
pub mod surface_outline;
pub mod test_pattern;
#[cfg(windows)]
pub mod windows;
