//! Miroar client core.
//!
//! It depends on no UI: the Tauri app only calls it, and a
//! native UI (SwiftUI) could take it over as is. Video never goes
//! through the WebView: [`session`] receives the datagrams, decrypts them,
//! repairs losses (FEC), and hands the frames to the system's [`platform`]
//! (on macOS: VideoToolbox decoding, Metal rendering in a native window).
//! A capture box plugged into the client ([`capture`]) shows in the same window,
//! without network or decoder: [`capture_session`] follows it.

pub mod actions;
pub mod annexb;
pub mod apps;
pub mod capabilities;
pub mod capture;
pub mod capture_session;
pub mod clock;
pub mod discovery;
pub mod hosts;
pub mod jitter;
pub mod local_api;
#[cfg(target_os = "macos")]
pub mod macos;
pub mod network;
pub mod placement;
pub mod platform;
pub mod receive_drops;
pub mod recovery;
pub mod session;
pub mod stats;
pub mod store;

pub use miroar_protocol as protocol;
