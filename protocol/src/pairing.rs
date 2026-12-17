//! PIN code pairing, with SPAKE2: the code never travels, not even encrypted.
//!
//! The server shows a 6-digit code; the user types it on the client.
//! SPAKE2 gives both sides the same key only if they have the same code,
//! and an attacker gets a single try per code: the server draws a new one
//! for every attempt. This key is used once, to send the lasting pairing
//! secret, which both sides keep for later sessions.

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
        write!(f, "invalid pairing exchange")
    }
}

impl std::error::Error for PairingError {}

/// A uniform 6-digit code (rejection sampling).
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

/// Client side: the first message to send.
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
    /// The shared key; different on each side if the codes differ, which the confirmation reveals.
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
