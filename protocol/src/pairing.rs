//! PIN code pairing, with SPAKE2: the code never travels, not even encrypted.
//!
//! The server shows a 6-digit code; the user types it on the client.
//! SPAKE2 gives both sides the same key only if they have the same code,
//! and an attacker gets a single try per code: the server draws a new one
//! for every attempt. This key is used once, to send the lasting pairing
//! secret, which both sides keep for later sessions.

use std::fmt;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use hkdf::Hkdf;
use sha2::Sha256;
use spake2::{Ed25519Group, Identity, Password, Spake2};

use crate::crypto::{self, CryptoError, KEY_LEN, Key, MessageCipher};

pub const PIN_DIGITS: usize = 6;

/// Wrong or abandoned codes in a row before pairing is locked.
pub const MAX_FAILED_PAIRINGS: u32 = 5;
/// About 700 guesses a day at most: half the codes would take years.
pub const PAIRING_LOCKOUT: Duration = Duration::from_secs(10 * 60);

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

/// Why the server refuses to start a pairing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PairingRefusal {
    InProgress,
    Locked { remaining: Duration },
}

/// Limits online guessing of the PIN: one pairing at a time, and none for
/// [`PAIRING_LOCKOUT`] after [`MAX_FAILED_PAIRINGS`] failures in a row.
#[derive(Debug, Default)]
pub struct PairingLimiter(Mutex<LimiterState>);

#[derive(Debug, Default)]
struct LimiterState {
    is_pairing: bool,
    failures: u32,
    locked_until: Option<Instant>,
}

impl PairingLimiter {
    pub fn begin(&self) -> Result<PairingAttempt<'_>, PairingRefusal> {
        self.begin_at(Instant::now())
    }

    fn begin_at(&self, now: Instant) -> Result<PairingAttempt<'_>, PairingRefusal> {
        let mut state = self.state();
        if let Some(until) = state.locked_until {
            if now < until {
                return Err(PairingRefusal::Locked { remaining: until - now });
            }
            state.locked_until = None;
            state.failures = 0;
        }
        if state.is_pairing {
            return Err(PairingRefusal::InProgress);
        }
        state.is_pairing = true;
        Ok(PairingAttempt { limiter: self, has_succeeded: false })
    }

    fn end(&self, has_succeeded: bool, now: Instant) {
        let mut state = self.state();
        state.is_pairing = false;
        if has_succeeded {
            state.failures = 0;
            return;
        }
        state.failures += 1;
        if state.failures >= MAX_FAILED_PAIRINGS {
            state.locked_until = Some(now + PAIRING_LOCKOUT);
        }
    }

    fn state(&self) -> MutexGuard<'_, LimiterState> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// A pairing in progress: dropped without [`PairingAttempt::succeed`], it counts as a failure
/// (wrong code, but also a client that leaves or stays silent).
pub struct PairingAttempt<'a> {
    limiter: &'a PairingLimiter,
    has_succeeded: bool,
}

impl PairingAttempt<'_> {
    pub fn succeed(mut self) {
        self.has_succeeded = true;
    }
}

impl Drop for PairingAttempt<'_> {
    fn drop(&mut self) {
        self.limiter.end(self.has_succeeded, Instant::now());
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

    #[test]
    fn one_pairing_at_a_time() {
        let limiter = PairingLimiter::default();
        let attempt = limiter.begin().unwrap();
        assert_eq!(limiter.begin().err(), Some(PairingRefusal::InProgress));
        attempt.succeed();
        assert!(limiter.begin().is_ok());
    }

    #[test]
    fn failures_in_a_row_lock_pairing_for_a_while() {
        let limiter = PairingLimiter::default();
        for _ in 0..MAX_FAILED_PAIRINGS - 1 {
            drop(limiter.begin().unwrap());
        }
        limiter.begin().unwrap().succeed();
        for _ in 0..MAX_FAILED_PAIRINGS {
            drop(limiter.begin().unwrap());
        }
        let now = Instant::now();
        assert!(matches!(limiter.begin_at(now), Err(PairingRefusal::Locked { .. })));
        assert!(limiter.begin_at(now + PAIRING_LOCKOUT + Duration::from_secs(1)).is_ok());
    }
}
