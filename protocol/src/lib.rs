//! Protocole de Miroar, partagé par le serveur Windows et le client.
//!
//! Aucune dépendance à un système ni à une interface : seulement des types,
//! leur encodage sur le réseau et les règles que les deux côtés appliquent
//! de la même façon (négociation du format, découpage des images en paquets).

pub mod capabilities;
pub mod fragment;
pub mod packet;
pub mod video;

/// Port UDP par défaut du serveur.
pub const DEFAULT_PORT: u16 = 47300;

/// Version du format des paquets : un client et un serveur de versions différentes refusent de se parler.
pub const PROTOCOL_VERSION: u8 = 1;
