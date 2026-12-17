//! Protocole de Miroar, partagé par le serveur Windows et le client.
//!
//! Aucune dépendance à un système ni à une interface : seulement des types,
//! leur encodage sur le réseau et les règles que les deux côtés appliquent
//! de la même façon (négociation du format, découpage et FEC, chiffrement,
//! appairage, messages de contrôle).

pub mod audio;
pub mod capabilities;
pub mod control;
pub mod crypto;
pub mod fec;
pub mod handshake;
pub mod logs;
pub mod packet;
pub mod pairing;
pub mod video;

use std::time::{SystemTime, UNIX_EPOCH};

/// Port TCP du canal de contrôle ; la vidéo et le son arrivent en UDP sur un port choisi par le client.
pub const DEFAULT_PORT: u16 = 47300;

/// Version du protocole : un client et un serveur de versions différentes refusent de se parler.
pub const PROTOCOL_VERSION: u8 = 2;

/// Microsecondes depuis l'époque Unix, horloge murale de la machine.
pub fn now_us() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_micros() as u64)
}
