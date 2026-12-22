//! Known hosts, pairings and identity of this client, in the app's data folder.
//!
//! The pairing secret is stored in plain text there, in a file readable by its owner
//! only: the Keychain would be safer, it is a planned improvement.

use std::fs;
use std::io::{self, Write};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use miroar_protocol::crypto::{self, Key};
use miroar_protocol::handshake::Identity;
use miroar_protocol::video::{HostDisplay, VideoFormat};
use serde::{Deserialize, Serialize};

use crate::actions::ActionSettings;
use crate::capture::{self, CaptureDevice, CaptureMode, DeviceKey};
use crate::platform::{DEFAULT_HDR_PEAK_NITS, Scaling, WindowMode, WindowOptions, WindowPlacement};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredHost {
    name: String,
    address: SocketAddr,
    #[serde(default)]
    server_id: Option<String>,
    #[serde(default)]
    secret: Option<String>,
    /// The host's displays at the last connection.
    #[serde(default)]
    displays: Vec<HostDisplay>,
    /// Display chosen by the user.
    #[serde(default)]
    display: Option<String>,
    /// Display watched at the last connection.
    #[serde(default)]
    last_display: Option<String>,
    /// Given to the commands of [`ActionSettings`] instead of its name.
    #[serde(default)]
    action_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredCapture {
    /// Given by this client, since the system's own may change.
    id: String,
    name: String,
    device: DeviceKey,
    /// Those of the box the last time it was plugged in.
    #[serde(default)]
    modes: Vec<CaptureMode>,
    /// Chosen by the user.
    #[serde(default)]
    mode: Option<CaptureMode>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredState {
    client_id: String,
    hosts: Vec<StoredHost>,
    #[serde(default)]
    captures: Vec<StoredCapture>,
    #[serde(default)]
    settings: StreamSettings,
}

/// Stream settings chosen in the app, requested from the server on every connection.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct StreamSettings {
    pub format: VideoFormat,
    pub window: WindowOptions,
    pub audio: bool,
    /// Correction packets added to each frame, as a % of its data packets.
    pub parity_percent: u8,
    /// [`NetworkInterface::name`](crate::network::NetworkInterface) to watch through; `None`: the
    /// system's choice.
    pub network_interface: Option<String>,
    pub actions: ActionSettings,
}

impl Default for StreamSettings {
    fn default() -> Self {
        Self {
            format: VideoFormat::default(),
            window: WindowOptions {
                mode: WindowMode::Borderless,
                placement: WindowPlacement::Remembered,
                show_stats: true,
                hdr_peak_nits: DEFAULT_HDR_PEAK_NITS,
                scaling: Scaling::default(),
                ..WindowOptions::default()
            },
            audio: true,
            parity_percent: 10,
            network_interface: None,
            actions: ActionSettings::default(),
        }
    }
}

/// A host, as the app shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HostEntry {
    pub name: String,
    pub address: SocketAddr,
    /// Known once paired, or when added from the local network.
    pub server_id: Option<String>,
    pub is_paired: bool,
    /// Known after a first connection.
    pub displays: Vec<HostDisplay>,
    /// The chosen display, otherwise the last one watched.
    pub display: Option<String>,
    /// Given to the stream's commands instead of its name; `None`: its name.
    pub action_name: Option<String>,
}

/// A saved capture box, as the app shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureEntry {
    pub id: String,
    pub name: String,
    pub is_plugged: bool,
    pub modes: Vec<CaptureMode>,
    /// The chosen mode, otherwise the default one.
    pub mode: Option<CaptureMode>,
}

pub struct ClientStore {
    path: Option<PathBuf>,
    state: StoredState,
}

impl ClientStore {
    /// `None`: in memory only (tests).
    pub fn open(path: Option<PathBuf>) -> Self {
        let state = path.as_deref().and_then(read_state).unwrap_or_default();
        let mut store = Self { path, state };
        if store.state.client_id.is_empty() {
            store.state.client_id = hex(&crypto::random_bytes::<16>());
            store.persist();
        }
        store
    }

    /// `~/Library/Application Support/Miroar/client.json` on macOS.
    pub fn default_path() -> Option<PathBuf> {
        dirs::data_dir().map(|dir| dir.join("Miroar").join("client.json"))
    }

    pub fn identity(&self, name: &str) -> Identity {
        Identity { id: self.state.client_id.clone(), name: name.to_owned() }
    }

    pub fn hosts(&self) -> Vec<HostEntry> {
        self.state
            .hosts
            .iter()
            .map(|host| HostEntry {
                name: host.name.clone(),
                address: host.address,
                server_id: host.server_id.clone(),
                is_paired: host.secret.is_some(),
                displays: host.displays.clone(),
                display: host.display.clone().or_else(|| host.last_display.clone()),
                action_name: host.action_name.clone(),
            })
            .collect()
    }

    /// Adds a host, or renames it if already known at this address (its pairing is kept).
    /// `server_id`: announced on the local network, it recognizes the host there.
    pub fn add_host(&mut self, name: &str, address: SocketAddr, server_id: Option<&str>) {
        match self.state.hosts.iter_mut().find(|host| host.address == address) {
            Some(host) => {
                host.name = name.to_owned();
                if host.secret.is_none() {
                    host.server_id = server_id.map(str::to_owned).or(host.server_id.take());
                }
            }
            None => self.state.hosts.push(StoredHost {
                name: name.to_owned(),
                address,
                server_id: server_id.map(str::to_owned),
                secret: None,
                displays: Vec::new(),
                display: None,
                last_display: None,
                action_name: None,
            }),
        }
        self.persist();
    }

    /// The host answered at a new address (new DHCP lease, other network card): its entry, pairing
    /// included, moves there. Refused if another entry already has that address.
    pub fn move_host(&mut self, from: SocketAddr, to: SocketAddr) -> bool {
        if self.find(to).is_some() {
            return false;
        }
        let Some(host) = self.state.hosts.iter_mut().find(|host| host.address == from) else {
            return false;
        };
        log::info!("Host {:?} moved from {from} to {to}", host.name);
        host.address = to;
        self.persist();
        true
    }

    pub fn remove_host(&mut self, address: SocketAddr) {
        self.state.hosts.retain(|host| host.address != address);
        self.persist();
    }

    pub fn host_name(&self, address: SocketAddr) -> Option<String> {
        self.find(address).map(|host| host.name.clone())
    }

    pub fn server_id(&self, address: SocketAddr) -> Option<String> {
        self.find(address)?.server_id.clone()
    }

    pub fn secret(&self, address: SocketAddr) -> Option<Key> {
        self.find(address)?.secret.as_deref().and_then(parse_hex)
    }

    pub fn save_pairing(&mut self, address: SocketAddr, server_id: &str, secret: &Key) {
        if let Some(host) = self.state.hosts.iter_mut().find(|host| host.address == address) {
            host.server_id = Some(server_id.to_owned());
            host.secret = Some(hex(secret));
            self.persist();
        }
    }

    /// Display to watch on this host; `None`: the host's default one.
    pub fn chosen_display(&self, address: SocketAddr) -> Option<String> {
        self.find(address)?.display.clone()
    }

    pub fn choose_display(&mut self, address: SocketAddr, display: Option<String>) {
        if let Some(host) = self.find_mut(address) {
            host.display = display;
            self.persist();
        }
    }

    pub fn save_displays(&mut self, address: SocketAddr, displays: Vec<HostDisplay>, watched: Option<String>) {
        if let Some(host) = self.find_mut(address) {
            host.displays = displays;
            host.last_display = watched;
            self.persist();
        }
    }

    /// `None` or blank: the commands get the host's name.
    pub fn set_action_name(&mut self, address: SocketAddr, name: Option<&str>) {
        if let Some(host) = self.find_mut(address) {
            host.action_name = name.map(str::trim).filter(|name| !name.is_empty()).map(str::to_owned);
            self.persist();
        }
    }

    pub fn forget_pairing(&mut self, address: SocketAddr) {
        if let Some(host) = self.state.hosts.iter_mut().find(|host| host.address == address) {
            host.secret = None;
            self.persist();
        }
    }

    /// The saved boxes, with what those plugged in announce.
    pub fn captures(&self, plugged: &[CaptureDevice]) -> Vec<CaptureEntry> {
        let found = capture::match_devices(&self.capture_keys(), plugged);
        self.state
            .captures
            .iter()
            .zip(found)
            .map(|(saved, device)| {
                let modes = device.map_or_else(|| saved.modes.clone(), |device| device.modes.clone());
                CaptureEntry {
                    id: saved.id.clone(),
                    name: saved.name.clone(),
                    is_plugged: device.is_some(),
                    mode: saved.mode.filter(|mode| modes.contains(mode)).or_else(|| capture::default_mode(&modes)),
                    modes,
                }
            })
            .collect()
    }

    /// Those plugged in and not saved.
    pub fn new_captures(&self, plugged: &[CaptureDevice]) -> Vec<CaptureDevice> {
        let saved = capture::match_devices(&self.capture_keys(), plugged);
        plugged.iter().filter(|device| !saved.iter().flatten().any(|known| known.id == device.id)).cloned().collect()
    }

    pub fn add_capture(&mut self, device: &CaptureDevice) {
        self.state.captures.push(StoredCapture {
            id: hex(&crypto::random_bytes::<8>()),
            name: device.name.clone(),
            device: device.key(),
            modes: device.modes.clone(),
            mode: None,
        });
        self.persist();
    }

    pub fn remove_capture(&mut self, id: &str) {
        self.state.captures.retain(|capture| capture.id != id);
        self.persist();
    }

    pub fn capture_name(&self, id: &str) -> Option<String> {
        self.state.captures.iter().find(|capture| capture.id == id).map(|capture| capture.name.clone())
    }

    pub fn choose_capture_mode(&mut self, id: &str, mode: CaptureMode) {
        if let Some(capture) = self.state.captures.iter_mut().find(|capture| capture.id == id) {
            capture.mode = Some(mode);
            self.persist();
        }
    }

    /// The device of a saved box, if it is plugged in. Where it is now is remembered: with two
    /// identical boxes, each stays itself.
    pub fn locate_capture(&mut self, id: &str, plugged: &[CaptureDevice]) -> Option<CaptureDevice> {
        let index = self.state.captures.iter().position(|capture| capture.id == id)?;
        let device = capture::match_devices(&self.capture_keys(), plugged)[index]?.clone();
        let capture = &mut self.state.captures[index];
        if capture.device != device.key() || capture.modes != device.modes {
            capture.device = device.key();
            capture.modes = device.modes.clone();
            self.persist();
        }
        Some(device)
    }

    fn capture_keys(&self) -> Vec<DeviceKey> {
        self.state.captures.iter().map(|capture| capture.device.clone()).collect()
    }

    pub fn settings(&self) -> StreamSettings {
        self.state.settings.clone()
    }

    pub fn save_settings(&mut self, settings: StreamSettings) {
        self.state.settings = settings;
        self.persist();
    }

    fn find(&self, address: SocketAddr) -> Option<&StoredHost> {
        self.state.hosts.iter().find(|host| host.address == address)
    }

    fn find_mut(&mut self, address: SocketAddr) -> Option<&mut StoredHost> {
        self.state.hosts.iter_mut().find(|host| host.address == address)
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

/// Written aside then renamed, so a crash never leaves half a file; readable by this user only.
pub(crate) fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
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

fn read_state(path: &Path) -> Option<StoredState> {
    let bytes = fs::read(path).ok()?;
    serde_json::from_slice(&bytes).inspect_err(|error| log::error!("Ignoring unreadable {path:?}: {error}")).ok()
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn parse_hex(text: &str) -> Option<Key> {
    let mut key = [0u8; 32];
    if text.len() != 64 {
        return None;
    }
    for (index, byte) in key.iter_mut().enumerate() {
        *byte = u8::from_str_radix(text.get(index * 2..index * 2 + 2)?, 16).ok()?;
    }
    Some(key)
}

#[cfg(test)]
mod tests {
    use miroar_protocol::video::Resolution;

    use super::*;

    fn address() -> SocketAddr {
        "192.168.1.20:47300".parse().unwrap()
    }

    #[test]
    fn renaming_keeps_the_pairing() {
        let mut store = ClientStore::open(None);
        store.add_host("PC", address(), None);
        store.save_pairing(address(), "server", &[3; 32]);
        store.add_host("Gaming host", address(), Some("other"));
        assert_eq!(
            store.hosts(),
            [HostEntry {
                name: "Gaming host".into(),
                address: address(),
                server_id: Some("server".into()),
                is_paired: true,
                displays: Vec::new(),
                display: None,
                action_name: None,
            }]
        );
        assert_eq!(store.secret(address()), Some([3; 32]));
        store.forget_pairing(address());
        assert_eq!(store.secret(address()), None);
    }

    #[test]
    fn a_blank_action_name_falls_back_to_the_host_name() {
        let mut store = ClientStore::open(None);
        store.add_host("NZXT", address(), None);
        store.set_action_name(address(), Some(" Atelier "));
        assert_eq!(store.hosts()[0].action_name.as_deref(), Some("Atelier"));
        store.add_host("NZXT-renamed", address(), None);
        assert_eq!(store.hosts()[0].action_name.as_deref(), Some("Atelier"));
        store.set_action_name(address(), Some("  "));
        assert_eq!(store.hosts()[0].action_name, None);
    }

    #[test]
    fn a_moved_host_keeps_its_pairing() {
        let mut store = ClientStore::open(None);
        let moved: SocketAddr = "192.168.1.42:47300".parse().unwrap();
        store.add_host("Gaming host", address(), Some("server"));
        store.save_pairing(address(), "server", &[3; 32]);
        assert!(store.move_host(address(), moved));
        assert_eq!(store.secret(moved), Some([3; 32]));
        assert_eq!(store.server_id(moved).as_deref(), Some("server"));
        store.add_host("Other", address(), None);
        assert!(!store.move_host(moved, address()));
    }

    #[test]
    fn the_chosen_display_wins_over_the_last_one_watched() {
        let mut store = ClientStore::open(None);
        store.add_host("Gaming host", address(), None);
        let display = |id: &str| HostDisplay {
            id: id.into(),
            name: String::new(),
            resolution: VideoFormat::default().resolution,
            refresh_hz: Some(165),
            is_primary: id == "main",
            is_hdr: false,
            can_stream: true,
        };
        store.save_displays(address(), vec![display("main"), display("side")], Some("main".into()));
        assert_eq!(store.hosts()[0].display.as_deref(), Some("main"));
        assert_eq!(store.chosen_display(address()), None);
        store.choose_display(address(), Some("side".into()));
        assert_eq!(store.hosts()[0].display.as_deref(), Some("side"));
        assert_eq!(store.hosts()[0].displays.len(), 2);
    }

    fn capture_box(id: &str, modes: &[CaptureMode]) -> CaptureDevice {
        CaptureDevice { id: id.into(), name: "Game box".into(), model: "game-box".into(), modes: modes.to_vec() }
    }

    fn full_hd(fps: u32) -> CaptureMode {
        CaptureMode { resolution: Resolution { width: 1920, height: 1080 }, fps, is_compressed: false }
    }

    #[test]
    fn a_capture_box_is_offered_until_saved_and_found_again_on_another_port() {
        let mut store = ClientStore::open(None);
        let modes = [full_hd(120), full_hd(60)];
        let plugged = [capture_box("port-1", &modes)];
        assert_eq!(store.new_captures(&plugged), plugged);
        store.add_capture(&plugged[0]);
        assert!(store.new_captures(&plugged).is_empty());
        let id = store.captures(&plugged)[0].id.clone();
        assert_eq!(store.captures(&plugged)[0].mode, Some(full_hd(60)));

        let moved = [capture_box("port-2", &modes)];
        assert!(store.captures(&moved)[0].is_plugged);
        assert_eq!(store.locate_capture(&id, &moved), Some(moved[0].clone()));
        assert_eq!(store.locate_capture(&id, &[]), None);
        let away = &store.captures(&[])[0];
        assert_eq!((away.is_plugged, away.modes.len()), (false, 2));
        assert_eq!(store.capture_name(&id).as_deref(), Some("Game box"));
        store.remove_capture(&id);
        assert!(store.captures(&moved).is_empty());
    }

    #[test]
    fn a_chosen_mode_the_box_no_longer_has_gives_way_to_the_default() {
        let mut store = ClientStore::open(None);
        store.add_capture(&capture_box("port-1", &[full_hd(120), full_hd(60)]));
        let id = store.captures(&[])[0].id.clone();
        store.choose_capture_mode(&id, full_hd(120));
        assert_eq!(store.captures(&[])[0].mode, Some(full_hd(120)));
        assert_eq!(store.captures(&[capture_box("port-1", &[full_hd(60)])])[0].mode, Some(full_hd(60)));
    }

    #[test]
    fn persists_identity_and_hosts() {
        let path = std::env::temp_dir().join(format!("miroar-client-{}.json", hex(&crypto::random_bytes::<4>())));
        let mut store = ClientStore::open(Some(path.clone()));
        store.add_host("PC", address(), None);
        let mut settings = StreamSettings::default();
        settings.window.mode = WindowMode::Fullscreen;
        settings.format.fps = 120;
        store.save_settings(settings);
        let reopened = ClientStore::open(Some(path.clone()));
        assert_eq!(reopened.identity("Mac").id, store.identity("Mac").id);
        assert_eq!(reopened.hosts().len(), 1);
        assert_eq!(reopened.settings().window.mode, WindowMode::Fullscreen);
        assert_eq!(reopened.settings().format.fps, 120);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        }
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn a_file_without_settings_gets_the_defaults() {
        let state: StoredState = serde_json::from_str(r#"{"clientId":"abc","hosts":[]}"#).unwrap();
        assert_eq!(state.settings, StreamSettings::default());
        assert!(state.captures.is_empty());
        let partial: StreamSettings = serde_json::from_str(r#"{"audio":false}"#).unwrap();
        assert!(!partial.audio);
        assert_eq!(partial.parity_percent, 10);
        let older: StreamSettings =
            serde_json::from_str(r#"{"window":{"mode":"windowed","placement":"center","showStats":false}}"#).unwrap();
        assert_eq!(older.window.hdr_peak_nits, DEFAULT_HDR_PEAK_NITS);
        assert_eq!(older.window.scaling, Scaling::Integer);
        assert_eq!((older.window.volume, older.window.is_muted, older.window.is_always_on_top), (100, false, false));
        assert!(older.window.has_outline);
        let out_of_range = WindowOptions { hdr_peak_nits: 20, ..WindowOptions::default() };
        assert_eq!(out_of_range.hdr_peak_nits(), 100);
    }
}
