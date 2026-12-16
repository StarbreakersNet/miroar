//! Cœur du client de Miroar.
//!
//! Il ne dépend d'aucune interface : l'app Tauri ne fait que l'appeler, et une
//! interface native (SwiftUI) pourra le reprendre tel quel. La vidéo ne passe
//! jamais par la WebView : réception ([`reassembly`]), décodage ([`decode`],
//! VideoToolbox) et affichage ([`render`], Metal) restent en Rust natif.

pub mod capabilities;
pub mod decode;
pub mod hosts;
pub mod reassembly;
pub mod render;
pub mod stats;

pub use miroar_protocol as protocol;
