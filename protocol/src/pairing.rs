//! Appairage par code PIN, avec SPAKE2 : le code ne circule jamais, même chiffré.
//!
//! Le serveur affiche un code à 6 chiffres ; l'utilisateur le tape sur le client.
//! SPAKE2 donne aux deux côtés la même clé seulement s'ils ont le même code,
//! et un attaquant n'a droit qu'à un essai par code : le serveur en tire un
//! nouveau à chaque tentative. Cette clé sert une fois, à transmettre le secret
//! d'appairage durable, que les deux côtés gardent pour les sessions suivantes.

use std::fmt;

use hkdf::Hkdf;
use sha2::Sha256;
use spake2::{Ed25519Group, Identity, Password, Spake2};

use crate::crypto::{self, CryptoError, KEY_LEN, Key, MessageCipher};

pub const PIN_DIGITS: usize = 6;

const CLIENT_IDENTITY: &[u8] = b"miroar client";
const SERVER_IDENTITY: &[u8] = b"miroar server";
const NO_NONCE: Key = [0; KEY_LEN];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PairingError;

impl fmt::Display for PairingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "échange d'appairage invalide")
    }
}

impl std::error::Error for PairingError {}

/// Un code de 6 chiffres, uniforme (tirage avec rejet).
pub fn generate_pin() -> String {
    const LIMIT: u32 = u32::MAX - u32::MAX % 1_000_000;
    loop {
        let value = u32::from_be_bytes(crypto::random_bytes());
        if value < LIMIT {
            return format!("{:06}", value % 1_000_000);
        }
    }
}

pub struct PairingExchange(Spake2<Ed25519Group>);

/// Côté client : premier message à envoyer.
pub fn start_client(pin: &str) -> (PairingExchange, Vec<u8>) {
    let (state, message) = Spake2::<Ed25519Group>::start_a(
        &Password::new(pin.trim()),
        &Identity::new(CLIENT_IDENTITY),
        &Identity::new(SERVER_IDENTITY),
    );
    (PairingExchange(state), message)
}

pub fn start_server(pin: &str) -> (PairingExchange, Vec<u8>) {
    let (state, message) = Spake2::<Ed25519Group>::start_b(
        &Password::new(pin),
        &Identity::new(CLIENT_IDENTITY),
        &Identity::new(SERVER_IDENTITY),
    );
    (PairingExchange(state), message)
}

impl PairingExchange {
    /// La clé partagée ; différente des deux côtés si les codes diffèrent, ce que révèle la confirmation.
    pub fn finish(self, peer_message: &[u8]) -> Result<PairingKey, PairingError> {
        let shared = self.0.finish(peer_message).map_err(|_| PairingError)?;
        let mut key = [0u8; KEY_LEN];
        Hkdf::<Sha256>::new(None, &shared).expand(b"miroar pairing", &mut key).map_err(|_| PairingError)?;
        Ok(PairingKey(key))
    }
}

pub struct PairingKey(Key);

impl PairingKey {
    pub fn confirmation(&self, role: &[u8]) -> Key {
        crypto::proof(&self.0, role, &NO_NONCE, &NO_NONCE)
    }

    pub fn verify(&self, role: &[u8], candidate: &[u8]) -> bool {
        crypto::verify_proof(&self.0, role, &NO_NONCE, &NO_NONCE, candidate)
    }

    pub fn seal_secret(&self, secret: &Key) -> Vec<u8> {
        let mut sealed = secret.to_vec();
        MessageCipher::new(&self.0).seal(&mut sealed);
        sealed
    }

    pub fn open_secret(&self, sealed: &[u8]) -> Result<Key, CryptoError> {
        let mut secret = sealed.to_vec();
        MessageCipher::new(&self.0).open(&mut secret)?;
        secret.try_into().map_err(|_| CryptoError)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exchange(client_pin: &str, server_pin: &str) -> (PairingKey, PairingKey) {
        let (client, client_message) = start_client(client_pin);
        let (server, server_message) = start_server(server_pin);
        (client.finish(&server_message).unwrap(), server.finish(&client_message).unwrap())
    }

    #[test]
    fn same_pin_gives_same_key() {
        let (client, server) = exchange("123456", "123456");
        assert!(server.verify(b"client", &client.confirmation(b"client")));
        let secret = [9; KEY_LEN];
        assert_eq!(client.open_secret(&server.seal_secret(&secret)), Ok(secret));
    }

    #[test]
    fn different_pin_is_detected() {
        let (client, server) = exchange("123456", "123457");
        assert!(!server.verify(b"client", &client.confirmation(b"client")));
        assert_eq!(client.open_secret(&server.seal_secret(&[9; KEY_LEN])), Err(CryptoError));
    }

    #[test]
    fn pin_has_six_digits() {
        for _ in 0..50 {
            let pin = generate_pin();
            assert_eq!(pin.len(), PIN_DIGITS);
            assert!(pin.chars().all(|c| c.is_ascii_digit()));
        }
    }
}
