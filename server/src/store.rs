//! Paired clients and server identity, in `%APPDATA%\Miroar\server.json`.
//!
//! The pairing secret is stored in plain text there, readable by the Windows user
//! only (their profile folder): like Sunshine's keys. Protecting it
//! with DPAPI is a possible improvement.

use std::fs;
use std::path::{Path, PathBuf};

use miroar_protocol::crypto::{self, Key};
use miroar_protocol::handshake::{Identity, PairingStore};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PairedClient {
    pub id: String,
    pub name: String,
    pub secret: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredState {
    server_id: String,
    clients: Vec<PairedClient>,
}

pub struct ServerStore {
    path: Option<PathBuf>,
    state: StoredState,
}

impl ServerStore {
    /// Reads the file if it exists; otherwise, a new identity. `None`: in memory only (tests).
    pub fn open(path: Option<PathBuf>) -> Self {
        let state = path.as_deref().and_then(read_state).unwrap_or_default();
        let mut store = Self { path, state };
        if store.state.server_id.is_empty() {
            store.state.server_id = hex(&crypto::random_bytes::<16>());
            store.persist();
        }
        store
    }

    pub fn default_path() -> Option<PathBuf> {
        dirs::config_dir().map(|dir| dir.join("Miroar").join("server.json"))
    }

    pub fn server_id(&self) -> &str {
        &self.state.server_id
    }

    pub fn clients(&self) -> &[PairedClient] {
        &self.state.clients
    }

    pub fn remove(&mut self, client_id: &str) {
        self.state.clients.retain(|client| client.id != client_id);
        self.persist();
    }

    fn persist(&self) {
        let Some(path) = &self.path else {
            return;
        };
        let written = path
            .parent()
            .map_or(Ok(()), fs::create_dir_all)
            .and_then(|()| fs::write(path, serde_json::to_vec_pretty(&self.state).unwrap_or_default()));
        if let Err(error) = written {
            log::error!("Cannot save {path:?}: {error}");
        }
    }
}

impl PairingStore for ServerStore {
    fn secret(&self, client_id: &str) -> Option<Key> {
        let client = self.state.clients.iter().find(|client| client.id == client_id)?;
        parse_hex(&client.secret)
    }

    fn save(&mut self, client: &Identity, secret: Key) {
        self.state.clients.retain(|known| known.id != client.id);
        self.state.clients.push(PairedClient {
            id: client.id.clone(),
            name: client.name.clone(),
            secret: hex(&secret),
        });
        self.persist();
    }
}

fn read_state(path: &Path) -> Option<StoredState> {
    let bytes = fs::read(path).ok()?;
    serde_json::from_slice(&bytes).inspect_err(|error| log::error!("Ignoring unreadable {path:?}: {error}")).ok()
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn parse_hex<const N: usize>(text: &str) -> Option<[u8; N]> {
    if text.len() != N * 2 {
        return None;
    }
    let mut bytes = [0u8; N];
    for (index, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(text.get(index * 2..index * 2 + 2)?, 16).ok()?;
    }
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_round_trip() {
        assert_eq!(hex(&[0, 15, 255]), "000fff");
        assert_eq!(parse_hex::<3>("000fff"), Some([0, 15, 255]));
        assert_eq!(parse_hex::<3>("000ff"), None);
        assert_eq!(parse_hex::<1>("zz"), None);
    }

    #[test]
    fn persists_clients_and_identity() {
        let path = std::env::temp_dir().join(format!("miroar-store-{}.json", hex(&crypto::random_bytes::<4>())));
        let mut store = ServerStore::open(Some(path.clone()));
        let client = Identity { id: "mac".into(), name: "Mac mini".into() };
        store.save(&client, [7; 32]);
        let reopened = ServerStore::open(Some(path.clone()));
        assert_eq!(reopened.server_id(), store.server_id());
        assert_eq!(reopened.secret("mac"), Some([7; 32]));
        store.remove("mac");
        assert_eq!(ServerStore::open(Some(path.clone())).secret("mac"), None);
        fs::remove_file(path).unwrap();
    }
}
