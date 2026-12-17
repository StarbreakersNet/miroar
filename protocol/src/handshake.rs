//! Poignée de main du canal de contrôle : version, appairage si besoin, authentification mutuelle, clés de session.
//!
//! 1. `Hello` des deux côtés ; le serveur dit s'il connaît déjà ce client.
//! 2. Sinon, appairage : le serveur affiche un PIN, le client le demande à l'utilisateur, SPAKE2 (voir `pairing`).
//! 3. Authentification : chacun prouve qu'il connaît le secret d'appairage, sur des nonces neufs.
//! 4. Clés de session dérivées du secret et des nonces ; la suite du canal est chiffrée.

use std::fmt;
use std::io::{self, Read, Write};

use crate::PROTOCOL_VERSION;
use crate::control::{Channel, ClientMessage, ErrorKind, ServerMessage};
use crate::crypto::{self, Key, SessionKeys};
use crate::pairing;

const CLIENT_ROLE: &[u8] = b"client";
const SERVER_ROLE: &[u8] = b"server";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    pub id: String,
    pub name: String,
}

#[derive(Debug)]
pub enum HandshakeError {
    Io(io::Error),
    /// L'autre côté a annoncé une erreur, ou on la lui annonce.
    Refused(ErrorKind),
    /// L'utilisateur n'a pas donné de code.
    Cancelled,
    Unexpected,
}

impl HandshakeError {
    pub fn kind(&self) -> Option<ErrorKind> {
        match self {
            Self::Refused(kind) => Some(*kind),
            _ => None,
        }
    }
}

impl fmt::Display for HandshakeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "connection: {error}"),
            Self::Refused(kind) => write!(f, "refused: {kind:?}"),
            Self::Cancelled => write!(f, "pairing cancelled"),
            Self::Unexpected => write!(f, "unexpected message"),
        }
    }
}

impl std::error::Error for HandshakeError {}

impl From<io::Error> for HandshakeError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

pub struct ClientOutcome {
    pub server: Identity,
    /// Le secret d'appairage, nouveau si l'appairage vient d'avoir lieu : à garder.
    pub secret: Key,
    pub keys: SessionKeys,
}

/// Côté client. `secret` : celui d'un appairage précédent avec ce serveur, s'il y en a un.
/// `ask_pin` est appelée si un appairage est nécessaire, quand le serveur affiche son code.
pub fn client_handshake<S: Read + Write>(
    channel: &mut Channel<S>,
    me: &Identity,
    secret: Option<Key>,
    ask_pin: &mut dyn FnMut() -> Option<String>,
) -> Result<ClientOutcome, HandshakeError> {
    channel.send(&ClientMessage::Hello {
        protocol_version: PROTOCOL_VERSION,
        client_id: me.id.clone(),
        client_name: me.name.clone(),
    })?;
    let (server, is_paired) = match channel.recv::<ServerMessage>()? {
        ServerMessage::Hello { protocol_version, server_id, server_name, is_paired } => {
            if protocol_version != PROTOCOL_VERSION {
                return Err(HandshakeError::Refused(ErrorKind::VersionMismatch));
            }
            (Identity { id: server_id, name: server_name }, is_paired)
        }
        other => return Err(refusal(other)),
    };
    let secret = match secret.filter(|_| is_paired) {
        Some(secret) => secret,
        None => pair_client(channel, ask_pin)?,
    };
    let client_nonce: Key = crypto::random_bytes();
    channel.send(&ClientMessage::Auth { nonce: client_nonce.to_vec() })?;
    let server_nonce = match channel.recv::<ServerMessage>()? {
        ServerMessage::AuthChallenge { nonce, proof } => {
            let nonce: Key = nonce.try_into().map_err(|_| HandshakeError::Unexpected)?;
            if !crypto::verify_proof(&secret, SERVER_ROLE, &client_nonce, &nonce, &proof) {
                return Err(HandshakeError::Refused(ErrorKind::AuthFailed));
            }
            nonce
        }
        other => return Err(refusal(other)),
    };
    let proof = crypto::proof(&secret, CLIENT_ROLE, &client_nonce, &server_nonce);
    channel.send(&ClientMessage::AuthProof { proof: proof.to_vec() })?;
    match channel.recv::<ServerMessage>()? {
        ServerMessage::AuthOk => {}
        other => return Err(refusal(other)),
    }
    let keys = crypto::derive_session_keys(&secret, &client_nonce, &server_nonce);
    channel.secure(&keys.client_to_server, &keys.server_to_client);
    Ok(ClientOutcome { server, secret, keys })
}

fn pair_client<S: Read + Write>(
    channel: &mut Channel<S>,
    ask_pin: &mut dyn FnMut() -> Option<String>,
) -> Result<Key, HandshakeError> {
    channel.send(&ClientMessage::PairRequest)?;
    match channel.recv::<ServerMessage>()? {
        ServerMessage::PairPinShown => {}
        other => return Err(refusal(other)),
    }
    let pin = ask_pin().ok_or(HandshakeError::Cancelled)?;
    let (exchange, message) = pairing::start_client(&pin);
    channel.send(&ClientMessage::PairStart { spake: message })?;
    let key = match channel.recv::<ServerMessage>()? {
        ServerMessage::PairChallenge { spake } => {
            exchange.finish(&spake).map_err(|_| HandshakeError::Refused(ErrorKind::WrongPin))?
        }
        other => return Err(refusal(other)),
    };
    channel.send(&ClientMessage::PairConfirm { proof: key.confirmation(CLIENT_ROLE).to_vec() })?;
    match channel.recv::<ServerMessage>()? {
        ServerMessage::PairResult { proof, sealed_secret } if key.verify(SERVER_ROLE, &proof) => {
            key.open_secret(&sealed_secret).map_err(|_| HandshakeError::Refused(ErrorKind::WrongPin))
        }
        ServerMessage::PairResult { .. } => Err(HandshakeError::Refused(ErrorKind::WrongPin)),
        other => Err(refusal(other)),
    }
}

fn refusal(message: ServerMessage) -> HandshakeError {
    match message {
        ServerMessage::Error { kind } => HandshakeError::Refused(kind),
        _ => HandshakeError::Unexpected,
    }
}

/// Clients appairés, gardés par le serveur.
pub trait PairingStore {
    fn secret(&self, client_id: &str) -> Option<Key>;
    fn save(&mut self, client: &Identity, secret: Key);
}

pub struct ServerOutcome {
    pub client: Identity,
    pub keys: SessionKeys,
}

/// Côté serveur. `show_pin` affiche le code d'appairage à l'utilisateur de l'hôte.
pub fn server_handshake<S: Read + Write>(
    channel: &mut Channel<S>,
    me: &Identity,
    store: &mut dyn PairingStore,
    show_pin: &mut dyn FnMut(&str),
) -> Result<ServerOutcome, HandshakeError> {
    let client = match channel.recv::<ClientMessage>()? {
        ClientMessage::Hello { protocol_version, client_id, client_name } => {
            if protocol_version != PROTOCOL_VERSION {
                return Err(refuse(channel, ErrorKind::VersionMismatch));
            }
            Identity { id: client_id, name: client_name }
        }
        _ => return Err(HandshakeError::Unexpected),
    };
    channel.send(&ServerMessage::Hello {
        protocol_version: PROTOCOL_VERSION,
        server_id: me.id.clone(),
        server_name: me.name.clone(),
        is_paired: store.secret(&client.id).is_some(),
    })?;
    let client_nonce = match channel.recv::<ClientMessage>()? {
        ClientMessage::PairRequest => {
            pair_server(channel, &client, store, show_pin)?;
            match channel.recv::<ClientMessage>()? {
                ClientMessage::Auth { nonce } => nonce,
                _ => return Err(HandshakeError::Unexpected),
            }
        }
        ClientMessage::Auth { nonce } => nonce,
        _ => return Err(HandshakeError::Unexpected),
    };
    let client_nonce: Key = client_nonce.try_into().map_err(|_| HandshakeError::Unexpected)?;
    let Some(secret) = store.secret(&client.id) else {
        return Err(refuse(channel, ErrorKind::NotPaired));
    };
    let server_nonce: Key = crypto::random_bytes();
    let proof = crypto::proof(&secret, SERVER_ROLE, &client_nonce, &server_nonce);
    channel.send(&ServerMessage::AuthChallenge { nonce: server_nonce.to_vec(), proof: proof.to_vec() })?;
    match channel.recv::<ClientMessage>()? {
        ClientMessage::AuthProof { proof }
            if crypto::verify_proof(&secret, CLIENT_ROLE, &client_nonce, &server_nonce, &proof) => {}
        _ => return Err(refuse(channel, ErrorKind::AuthFailed)),
    }
    channel.send(&ServerMessage::AuthOk)?;
    let keys = crypto::derive_session_keys(&secret, &client_nonce, &server_nonce);
    channel.secure(&keys.server_to_client, &keys.client_to_server);
    Ok(ServerOutcome { client, keys })
}

fn pair_server<S: Read + Write>(
    channel: &mut Channel<S>,
    client: &Identity,
    store: &mut dyn PairingStore,
    show_pin: &mut dyn FnMut(&str),
) -> Result<(), HandshakeError> {
    let pin = pairing::generate_pin();
    show_pin(&pin);
    channel.send(&ServerMessage::PairPinShown)?;
    let ClientMessage::PairStart { spake } = channel.recv::<ClientMessage>()? else {
        return Err(HandshakeError::Unexpected);
    };
    let (exchange, message) = pairing::start_server(&pin);
    channel.send(&ServerMessage::PairChallenge { spake: message })?;
    let Ok(key) = exchange.finish(&spake) else {
        return Err(refuse(channel, ErrorKind::WrongPin));
    };
    match channel.recv::<ClientMessage>()? {
        ClientMessage::PairConfirm { proof } if key.verify(CLIENT_ROLE, &proof) => {}
        _ => return Err(refuse(channel, ErrorKind::WrongPin)),
    }
    let secret: Key = crypto::random_bytes();
    store.save(client, secret);
    channel.send(&ServerMessage::PairResult {
        proof: key.confirmation(SERVER_ROLE).to_vec(),
        sealed_secret: key.seal_secret(&secret),
    })?;
    Ok(())
}

/// Annonce l'erreur au client (au mieux) et la rend.
fn refuse<S: Read + Write>(channel: &mut Channel<S>, kind: ErrorKind) -> HandshakeError {
    let _ = channel.send(&ServerMessage::Error { kind });
    HandshakeError::Refused(kind)
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::net::{TcpListener, TcpStream};
    use std::sync::mpsc;
    use std::thread;

    use super::*;

    #[derive(Default)]
    struct MemoryStore(HashMap<String, Key>);

    impl PairingStore for MemoryStore {
        fn secret(&self, client_id: &str) -> Option<Key> {
            self.0.get(client_id).copied()
        }

        fn save(&mut self, client: &Identity, secret: Key) {
            self.0.insert(client.id.clone(), secret);
        }
    }

    fn identity(name: &str) -> Identity {
        Identity { id: format!("{name}-id"), name: name.into() }
    }

    /// Lance le serveur dans un thread ; le PIN qu'il affiche arrive au client par un canal.
    fn run(
        store: MemoryStore,
        secret: Option<Key>,
        typed_pin: Option<&'static str>,
    ) -> (Result<ClientOutcome, HandshakeError>, Result<ServerOutcome, HandshakeError>, MemoryStore) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let (pin_sender, pin_receiver) = mpsc::channel::<String>();
        let server = thread::spawn(move || {
            let mut store = store;
            let (stream, _) = listener.accept().unwrap();
            let mut channel = Channel::from_tcp(stream).unwrap();
            let outcome = server_handshake(&mut channel, &identity("pc"), &mut store, &mut |pin| {
                pin_sender.send(pin.to_owned()).unwrap();
            });
            if outcome.is_ok() {
                channel.send(&ServerMessage::Pong { client_time_us: 1, server_time_us: 2 }).unwrap();
            }
            (outcome, store)
        });
        let mut channel = Channel::from_tcp(TcpStream::connect(address).unwrap()).unwrap();
        let client = client_handshake(&mut channel, &identity("mac"), secret, &mut || {
            let shown = pin_receiver.recv().ok()?;
            Some(typed_pin.map_or(shown, str::to_owned))
        });
        if client.is_ok() {
            let pong = channel.recv::<ServerMessage>().unwrap();
            assert_eq!(pong, ServerMessage::Pong { client_time_us: 1, server_time_us: 2 });
        }
        drop(channel);
        let (server, store) = server.join().unwrap();
        (client, server, store)
    }

    #[test]
    fn pairs_then_resumes_with_the_secret() {
        let (client, server, store) = run(MemoryStore::default(), None, None);
        let client = client.unwrap();
        let server = server.unwrap();
        assert_eq!(client.keys, server.keys);
        assert_eq!(client.server.name, "pc");
        assert_eq!(store.secret("mac-id"), Some(client.secret));

        let (again, server_again, _) = run(store, Some(client.secret), None);
        let again = again.unwrap();
        assert_eq!(again.secret, client.secret);
        assert_ne!(again.keys.media, client.keys.media);
        assert_eq!(again.keys, server_again.unwrap().keys);
    }

    #[test]
    fn wrong_pin_is_refused() {
        let (client, server, store) = run(MemoryStore::default(), None, Some("000000"));
        assert_eq!(client.err().and_then(|e| e.kind()), Some(ErrorKind::WrongPin));
        assert_eq!(server.err().and_then(|e| e.kind()), Some(ErrorKind::WrongPin));
        assert_eq!(store.secret("mac-id"), None);
    }

    #[test]
    fn forgotten_client_pairs_again() {
        let (client, server, _) = run(MemoryStore::default(), Some([5; 32]), None);
        assert!(client.is_ok() && server.is_ok());
    }

    #[test]
    fn stale_secret_fails_authentication() {
        let mut store = MemoryStore::default();
        store.save(&identity("mac"), [1; 32]);
        let (client, server, _) = run(store, Some([2; 32]), None);
        assert_eq!(client.err().and_then(|e| e.kind()), Some(ErrorKind::AuthFailed));
        assert!(server.is_err());
    }
}
