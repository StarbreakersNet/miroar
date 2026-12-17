//! Chiffrement des datagrammes et du canal de contrôle (AES-256-GCM), et dérivation des clés.
//!
//! AES-GCM plutôt que ChaCha20 : les processeurs des deux côtés l'accélèrent
//! (AES-NI, extensions ARMv8), ce qui compte à 800 Mbit/s. Un nonce ne sert
//! jamais deux fois avec la même clé : celle des datagrammes est neuve à chaque
//! session, et leur nonce vient de (type, image, fragment), uniques dans une session.

use std::fmt;

use aes_gcm::aead::{AeadInOut, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce, Tag};
use hkdf::Hkdf;
use hmac::{Hmac, Mac};
use sha2::Sha256;

use crate::packet::{HEADER_LEN, PacketHeader};

pub const KEY_LEN: usize = 32;
pub const TAG_LEN: usize = 16;

pub type Key = [u8; KEY_LEN];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CryptoError;

impl fmt::Display for CryptoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "message altéré ou clé différente")
    }
}

impl std::error::Error for CryptoError {}

pub fn random_bytes<const N: usize>() -> [u8; N] {
    let mut bytes = [0u8; N];
    getrandom::fill(&mut bytes).expect("générateur aléatoire du système");
    bytes
}

/// Chiffre et déchiffre les datagrammes d'une session.
#[derive(Clone)]
pub struct PacketCipher(Aes256Gcm);

impl PacketCipher {
    pub fn new(key: &Key) -> Self {
        Self(Aes256Gcm::new(key.into()))
    }

    /// Écrit dans `out` (vidé d'abord) l'en-tête, le fragment chiffré et l'étiquette.
    pub fn seal_datagram(&self, header: &PacketHeader, payload: &[u8], out: &mut Vec<u8>) {
        out.clear();
        header.write_to(out);
        out.extend_from_slice(payload);
        let (aad, body) = out.split_at_mut(HEADER_LEN);
        let tag = self
            .0
            .encrypt_inout_detached(&packet_nonce(header), aad, body.into())
            .expect("fragment sous la taille limite d'AES-GCM");
        out.extend_from_slice(&tag);
    }

    /// Vérifie et déchiffre un datagramme sur place ; rend l'en-tête et le fragment en clair.
    pub fn open_datagram<'a>(&self, datagram: &'a mut [u8]) -> Result<(PacketHeader, &'a [u8]), DatagramError> {
        if datagram.len() < HEADER_LEN + TAG_LEN {
            return Err(DatagramError::TooShort(datagram.len()));
        }
        let (aad, rest) = datagram.split_at_mut(HEADER_LEN);
        let header =
            PacketHeader::parse(aad.as_ref().try_into().expect("en-tête complet")).map_err(DatagramError::Packet)?;
        let (body, tag) = rest.split_at_mut(rest.len() - TAG_LEN);
        let tag = Tag::try_from(&tag[..]).expect("étiquette de 16 octets");
        self.0
            .decrypt_inout_detached(&packet_nonce(&header), aad, (&mut body[..]).into(), &tag)
            .map_err(|_| DatagramError::Crypto)?;
        Ok((header, body))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DatagramError {
    TooShort(usize),
    Packet(crate::packet::PacketError),
    Crypto,
}

impl fmt::Display for DatagramError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooShort(len) => write!(f, "datagramme trop court ({len} octets)"),
            Self::Packet(error) => error.fmt(f),
            Self::Crypto => CryptoError.fmt(f),
        }
    }
}

impl std::error::Error for DatagramError {}

fn packet_nonce(header: &PacketHeader) -> Nonce<aes_gcm::aead::consts::U12> {
    let mut nonce = [0u8; 12];
    nonce[0] = header.kind as u8;
    nonce[1..5].copy_from_slice(&header.frame_index.to_be_bytes());
    nonce[5..7].copy_from_slice(&header.shard_index.to_be_bytes());
    nonce.into()
}

/// Chiffre les messages d'un sens du canal de contrôle : le nonce est un compteur.
pub struct MessageCipher {
    cipher: Aes256Gcm,
    counter: u64,
}

impl MessageCipher {
    pub fn new(key: &Key) -> Self {
        Self { cipher: Aes256Gcm::new(key.into()), counter: 0 }
    }

    fn next_nonce(&mut self) -> Nonce<aes_gcm::aead::consts::U12> {
        let mut nonce = [0u8; 12];
        nonce[4..].copy_from_slice(&self.counter.to_be_bytes());
        self.counter += 1;
        nonce.into()
    }

    /// Chiffre `message` sur place et y ajoute l'étiquette.
    pub fn seal(&mut self, message: &mut Vec<u8>) {
        let nonce = self.next_nonce();
        let tag = self
            .cipher
            .encrypt_inout_detached(&nonce, &[], message.as_mut_slice().into())
            .expect("message sous la taille limite d'AES-GCM");
        message.extend_from_slice(&tag);
    }

    /// Vérifie et déchiffre sur place ; retire l'étiquette.
    pub fn open(&mut self, message: &mut Vec<u8>) -> Result<(), CryptoError> {
        if message.len() < TAG_LEN {
            return Err(CryptoError);
        }
        let tag_start = message.len() - TAG_LEN;
        let tag = Tag::try_from(&message[tag_start..]).map_err(|_| CryptoError)?;
        message.truncate(tag_start);
        let nonce = self.next_nonce();
        self.cipher.decrypt_inout_detached(&nonce, &[], message.as_mut_slice().into(), &tag).map_err(|_| CryptoError)
    }
}

/// Clés d'une session, dérivées du secret d'appairage et des deux nonces de la poignée de main.
#[derive(Clone, PartialEq, Eq)]
pub struct SessionKeys {
    pub media: Key,
    pub client_to_server: Key,
    pub server_to_client: Key,
}

impl fmt::Debug for SessionKeys {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SessionKeys(…)")
    }
}

pub fn derive_session_keys(secret: &Key, client_nonce: &Key, server_nonce: &Key) -> SessionKeys {
    let salt = [client_nonce.as_slice(), server_nonce.as_slice()].concat();
    let hkdf = Hkdf::<Sha256>::new(Some(&salt), secret);
    let expand = |label: &[u8]| {
        let mut key = [0u8; KEY_LEN];
        hkdf.expand(label, &mut key).expect("32 octets, sous la limite de HKDF");
        key
    };
    SessionKeys {
        media: expand(b"miroar media"),
        client_to_server: expand(b"miroar control client"),
        server_to_client: expand(b"miroar control server"),
    }
}

/// Preuve qu'un côté connaît `key`, liée au rôle et aux nonces de la session.
pub fn proof(key: &Key, role: &[u8], client_nonce: &Key, server_nonce: &Key) -> Key {
    proof_mac(key, role, client_nonce, server_nonce).finalize().into_bytes().into()
}

/// Comparaison en temps constant.
pub fn verify_proof(key: &Key, role: &[u8], client_nonce: &Key, server_nonce: &Key, candidate: &[u8]) -> bool {
    proof_mac(key, role, client_nonce, server_nonce).verify_slice(candidate).is_ok()
}

fn proof_mac(key: &Key, role: &[u8], client_nonce: &Key, server_nonce: &Key) -> Hmac<Sha256> {
    let mut mac = <Hmac<Sha256> as hmac::KeyInit>::new_from_slice(key).expect("HMAC accepte toute clé");
    mac.update(role);
    mac.update(client_nonce);
    mac.update(server_nonce);
    mac
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::packet::PacketKind;

    fn header() -> PacketHeader {
        PacketHeader {
            kind: PacketKind::Video,
            is_keyframe: false,
            frame_index: 9,
            frame_len: 5,
            shard_index: 0,
            data_shards: 1,
            parity_shards: 0,
            capture_time_us: 1,
        }
    }

    #[test]
    fn datagram_round_trip() {
        let cipher = PacketCipher::new(&[7; KEY_LEN]);
        let mut datagram = Vec::new();
        cipher.seal_datagram(&header(), b"hello", &mut datagram);
        assert_eq!(datagram.len(), HEADER_LEN + 5 + TAG_LEN);
        assert_ne!(&datagram[HEADER_LEN..HEADER_LEN + 5], b"hello");
        let (parsed, payload) = cipher.open_datagram(&mut datagram).unwrap();
        assert_eq!((parsed, payload), (header(), &b"hello"[..]));
    }

    #[test]
    fn rejects_tampered_header_or_wrong_key() {
        let cipher = PacketCipher::new(&[7; KEY_LEN]);
        let mut datagram = Vec::new();
        cipher.seal_datagram(&header(), b"hello", &mut datagram);

        let mut tampered = datagram.clone();
        tampered[9] ^= 1;
        assert_eq!(cipher.open_datagram(&mut tampered).err(), Some(DatagramError::Crypto));

        let other = PacketCipher::new(&[8; KEY_LEN]);
        assert_eq!(other.open_datagram(&mut datagram).err(), Some(DatagramError::Crypto));
    }

    #[test]
    fn messages_round_trip_in_order_only() {
        let key = [3; KEY_LEN];
        let (mut sender, mut receiver) = (MessageCipher::new(&key), MessageCipher::new(&key));
        let mut first = b"un".to_vec();
        let mut second = b"deux".to_vec();
        sender.seal(&mut first);
        sender.seal(&mut second);
        assert_eq!(receiver.open(&mut second.clone()), Err(CryptoError));
        let mut receiver = MessageCipher::new(&key);
        receiver.open(&mut first).unwrap();
        receiver.open(&mut second).unwrap();
        assert_eq!((first, second), (b"un".to_vec(), b"deux".to_vec()));
    }

    #[test]
    fn session_keys_depend_on_nonces() {
        let a = derive_session_keys(&[1; 32], &[2; 32], &[3; 32]);
        let b = derive_session_keys(&[1; 32], &[2; 32], &[4; 32]);
        assert_ne!(a.media, b.media);
        assert_ne!(a.client_to_server, a.server_to_client);
    }

    #[test]
    fn proofs_are_bound_to_role() {
        let proof = proof(&[1; 32], b"server", &[2; 32], &[3; 32]);
        assert!(verify_proof(&[1; 32], b"server", &[2; 32], &[3; 32], &proof));
        assert!(!verify_proof(&[1; 32], b"client", &[2; 32], &[3; 32], &proof));
    }
}
