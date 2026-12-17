//! Serveur de Miroar.
//!
//! [`control`] accepte un client à la fois sur TCP : poignée de main
//! (appairage, authentification), puis démarrage du flux. [`media`] définit ce
//! qu'un système doit fournir (image encodée, son) ; [`stream`] l'envoie en UDP
//! avec FEC et chiffrement. Sous Windows, la capture (DXGI), l'encodage (NVENC)
//! et le son (WASAPI) sont dans [`windows`] ; [`test_pattern`] fournit une mire
//! partout, pour les tests et pour essayer la chaîne sans carte NVIDIA.
//! [`update`] installe les nouvelles versions quand aucun client ne regarde.

pub mod audio_packets;
pub mod check;
pub mod config;
pub mod control;
pub mod media;
pub mod store;
pub mod stream;
pub mod test_pattern;
pub mod update;
#[cfg(windows)]
pub mod windows;
