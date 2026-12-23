//! Paired clients and server identity, in `server.json` (see `HostPaths`).
//!
//! On Windows, each pairing secret is sealed with DPAPI (`dpapi:` prefix): a copy of
//! the file (backup, roaming profile, another account or computer) does not give it away.
//! Elsewhere (tests, test pattern), it is plain hex in a file readable by its owner only.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use miroar_protocol::crypto::{self, KEY_LEN, Key};
use miroar_protocol::handshake::{Identity, PairingStore};
use serde::{Deserialize, Serialize};

use crate::config::HostPaths;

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

/// Who can open the sealed secrets: this Windows user, or the computer (the host started with
/// Windows runs as the system, and its files are only readable by the system and administrators).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sealing {
    User,
    Machine,
}

pub struct ServerStore {
    path: Option<PathBuf>,
    sealing: Sealing,
    state: StoredState,
}

impl ServerStore {
    /// Reads the file if it exists; otherwise, a new identity. `None`: in memory only (tests).
    pub fn open(path: Option<PathBuf>) -> Self {
        Self::open_sealed(path, Sealing::User)
    }

    pub fn open_sealed(path: Option<PathBuf>, sealing: Sealing) -> Self {
        let (path, state) = open_state(path);
        let mut store = Self { path, sealing, state };
        let mut is_changed = store.seal_plain_secrets();
        if store.state.server_id.is_empty() {
            store.state.server_id = hex(&crypto::random_bytes::<16>());
            is_changed = true;
        }
        if is_changed {
            store.persist();
        }
        store
    }

    pub fn default_path() -> Option<PathBuf> {
        HostPaths::user().map(|paths| paths.store)
    }

    /// Copies the identity and the pairings to `to`, their secrets sealed again for `sealing`, when
    /// the host moves between the user's files and the computer's. Without `from`, nothing is copied.
    pub fn copy(from: &Path, to: &Path, sealing: Sealing) -> Result<(), String> {
        let Some(mut state) = read_state(from)? else {
            return Ok(());
        };
        for client in &mut state.clients {
            if let Some(secret) = open_secret(&client.secret) {
                client.secret = seal(&secret, sealing).unwrap_or_else(|| hex(&secret));
            }
        }
        let bytes = serde_json::to_vec_pretty(&state).map_err(|error| error.to_string())?;
        write_private(to, &bytes).map_err(|error| format!("{}: {error}", to.display()))
    }

    pub fn server_id(&self) -> &str {
        &self.state.server_id
    }

    pub fn clients(&self) -> &[PairedClient] {
        &self.state.clients
    }

    /// Clients paired under an older name, or whose device was renamed since.
    pub fn update_name(&mut self, client: &Identity) {
        let known = self.state.clients.iter_mut().find(|known| known.id == client.id);
        if let Some(known) = known.filter(|known| known.name != client.name) {
            log::info!("Paired client {:?} is now named {:?}", known.name, client.name);
            known.name.clone_from(&client.name);
            self.persist();
        }
    }

    pub fn remove(&mut self, client_id: &str) {
        self.state.clients.retain(|client| client.id != client_id);
        self.persist();
    }

    /// Secrets written before DPAPI sealing, or while it failed.
    fn seal_plain_secrets(&mut self) -> bool {
        let mut is_changed = false;
        for client in &mut self.state.clients {
            if client.secret.starts_with(SEALED_PREFIX) {
                continue;
            }
            if let Some(sealed) = parse_hex::<KEY_LEN>(&client.secret).and_then(|secret| seal(&secret, self.sealing)) {
                client.secret = sealed;
                is_changed = true;
            }
        }
        is_changed
    }

    fn persist(&self) {
        let Some(path) = &self.path else {
            return;
        };
        if let Err(error) = write_private(path, &serde_json::to_vec_pretty(&self.state).unwrap_or_default()) {
            log::error!("Cannot save {path:?}: {error}");
        }
    }
}

impl PairingStore for ServerStore {
    fn secret(&self, client_id: &str) -> Option<Key> {
        let client = self.state.clients.iter().find(|client| client.id == client_id)?;
        let secret = open_secret(&client.secret);
        if secret.is_none() {
            log::warn!("Cannot read the pairing secret of {:?}: it must pair again", client.name);
        }
        secret
    }

    fn save(&mut self, client: &Identity, secret: Key) {
        self.state.clients.retain(|known| known.id != client.id);
        self.state.clients.push(PairedClient {
            id: client.id.clone(),
            name: client.name.clone(),
            secret: seal(&secret, self.sealing).unwrap_or_else(|| hex(&secret)),
        });
        self.persist();
    }
}

/// Written aside then renamed, so a crash never leaves half a file; readable by this user only.
fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let temp = path.with_extension("json.tmp");
    let mut file = fs::File::create(&temp)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        file.set_permissions(fs::Permissions::from_mode(0o600))?;
    }
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    fs::rename(&temp, path)
}

/// The path is dropped when its file is unreadable and cannot be set aside: nothing is then saved.
fn open_state(path: Option<PathBuf>) -> (Option<PathBuf>, StoredState) {
    match path.as_deref().map_or(Ok(None), read_state) {
        Ok(state) => (path, state.unwrap_or_default()),
        Err(error) => {
            log::error!("Pairings ignored: {error}");
            (path.filter(|path| set_aside(path)), StoredState::default())
        }
    }
}

/// `None`: no file yet.
fn read_state(path: &Path) -> Result<Option<StoredState>, String> {
    let describe = |error: &dyn std::fmt::Display| format!("{}: {error}", path.display());
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map(Some).map_err(|error| describe(&error)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(describe(&error)),
    }
}

/// An unreadable file (written by a newer version, or damaged) is kept beside the new one, never
/// overwritten. `false`: it is still in place.
pub(crate) fn set_aside(path: &Path) -> bool {
    let seconds = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_secs());
    let kept = path.with_extension(format!("unreadable-{seconds}"));
    match fs::rename(path, &kept) {
        Ok(()) => {
            log::warn!("Unreadable {path:?} kept as {kept:?}");
            true
        }
        Err(error) => {
            log::error!("Cannot set the unreadable {path:?} aside: {error}");
            false
        }
    }
}

const SEALED_PREFIX: &str = "dpapi:";

/// `None`: sealing is unavailable (not Windows) or failed; the secret then stays in hex.
fn seal(secret: &Key, sealing: Sealing) -> Option<String> {
    #[cfg(windows)]
    {
        match crate::windows::dpapi::protect(secret, sealing) {
            Ok(sealed) => return Some(format!("{SEALED_PREFIX}{}", hex(&sealed))),
            Err(error) => log::warn!("Cannot seal a pairing secret with DPAPI, kept in plain text: {error}"),
        }
    }
    #[cfg(not(windows))]
    let _ = (secret, sealing);
    None
}

fn open_secret(stored: &str) -> Option<Key> {
    let Some(sealed) = stored.strip_prefix(SEALED_PREFIX) else {
        return parse_hex(stored);
    };
    #[cfg(windows)]
    {
        let sealed = parse_hex_bytes(sealed)?;
        crate::windows::dpapi::unprotect(&sealed).ok()?.try_into().ok()
    }
    #[cfg(not(windows))]
    {
        let _ = sealed;
        None
    }
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn parse_hex<const N: usize>(text: &str) -> Option<[u8; N]> {
    parse_hex_bytes(text)?.try_into().ok()
}

fn parse_hex_bytes(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        return None;
    }
    (0..text.len()).step_by(2).map(|index| u8::from_str_radix(text.get(index..index + 2)?, 16).ok()).collect()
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
        #[cfg(windows)]
        assert!(!fs::read_to_string(&path).unwrap().contains(&hex(&[7; 32])));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        }
        store.update_name(&Identity { id: "mac".into(), name: "Mac mini de Léa".into() });
        assert_eq!(ServerStore::open(Some(path.clone())).clients()[0].name, "Mac mini de Léa");
        store.remove("mac");
        assert_eq!(ServerStore::open(Some(path.clone())).secret("mac"), None);
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn copies_keep_the_pairings() {
        let dir = std::env::temp_dir().join(format!("miroar-store-copy-{}", hex(&crypto::random_bytes::<4>())));
        let (from, to) = (dir.join("user.json"), dir.join("machine").join("server.json"));
        let mut store = ServerStore::open(Some(from.clone()));
        store.save(&Identity { id: "mac".into(), name: "Mac mini".into() }, [9; 32]);
        ServerStore::copy(&from, &to, Sealing::Machine).unwrap();
        let copied = ServerStore::open_sealed(Some(to), Sealing::Machine);
        assert_eq!((copied.server_id(), copied.secret("mac")), (store.server_id(), Some([9; 32])));
        assert_eq!(ServerStore::copy(&dir.join("none.json"), &dir.join("other.json"), Sealing::User), Ok(()));
        assert!(!dir.join("other.json").exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn an_unreadable_file_is_kept_aside() {
        let dir = std::env::temp_dir().join(format!("miroar-store-kept-{}", hex(&crypto::random_bytes::<4>())));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("server.json");
        fs::write(&path, r#"{"serverId":"abc","clients":"later"}"#).unwrap();
        assert!(ServerStore::copy(&path, &dir.join("copy.json"), Sealing::Machine).is_err());
        let store = ServerStore::open(Some(path.clone()));
        assert!(store.clients().is_empty());
        assert_eq!(ServerStore::open(Some(path)).server_id(), store.server_id());
        let names = fs::read_dir(&dir).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap());
        assert_eq!(names.filter(|name| name.starts_with("server.unreadable-")).count(), 1);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn plain_secrets_stay_readable() {
        assert_eq!(open_secret(&hex(&[7; 32])), Some([7; 32]));
        assert_eq!(open_secret("dpapi:zz"), None);
    }
}
