//! Cœur du client de Miroar.
//!
//! Il ne dépend d'aucune interface : l'app Tauri ne fait que l'appeler, et une
//! interface native (SwiftUI) pourra le reprendre tel quel. La vidéo ne passe
//! jamais par la WebView : [`session`] reçoit les datagrammes, les déchiffre,
//! répare les pertes (FEC), et confie les images à la [`platform`] du système
//! (sur macOS : décodage VideoToolbox, rendu Metal dans une fenêtre native).

pub mod annexb;
pub mod capabilities;
pub mod clock;
pub mod hosts;
pub mod jitter;
#[cfg(target_os = "macos")]
pub mod macos;
pub mod placement;
pub mod platform;
pub mod session;
pub mod stats;
pub mod store;

pub use miroar_protocol as protocol;
