//! Server and client updates, like baskul: the newest GitHub release of the channel
//! is compared with the running version, its archive is downloaded in the background and
//! verified (size, then SHA-256 checksum from `SHA256SUMS`). It is then installed when
//! the program decides: client button, client closing, host without a session.
//!
//! The GitHub API is called without an account: the repository must be public.

mod fetch;
mod install;
mod notes;
mod release;
mod version;

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde::Serialize;
use sha2::{Digest, Sha256};

pub use install::{Program, relaunch};
pub use version::{Channel, Version};

pub const REPO: &str = "StarbreakersNet/miroar";
const FIRST_CHECK: Duration = Duration::from_secs(30);
const CHECK_EVERY: Duration = Duration::from_secs(6 * 3600);
/// Time to change one's mind after picking a channel, before its version installs by itself.
const CHANNEL_DELAY: Duration = Duration::from_secs(120);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ErrorKind {
    Unreachable,
    NotPublished,
    InvalidResponse,
    DownloadFailed,
    ChecksumMismatch,
    InstallFailed,
    NothingToInstall,
}

/// `kind` is translated by the UI; `message` is the technical detail.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Error {
    pub kind: ErrorKind,
    pub message: String,
}

impl Error {
    pub fn new(kind: ErrorKind, message: impl ToString) -> Self {
        Self { kind, message: message.to_string() }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}: {}", self.kind, self.message)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum State {
    Idle,
    Checking,
    UpToDate,
    /// To install by hand: no archive for this system, or download failed.
    Available {
        version: String,
        notes: String,
        url: String,
    },
    Downloading {
        version: String,
        notes: String,
        done: u64,
        total: u64,
    },
    /// Downloaded and verified: it only needs installing.
    Ready {
        version: String,
        notes: String,
        url: String,
    },
    Installing {
        version: String,
    },
    Failed {
        error: Error,
    },
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Info {
    #[serde(flatten)]
    pub state: State,
    pub current: &'static str,
    /// Published notes of the running version, from the last check that could read them.
    pub current_notes: Option<String>,
    /// Last check, in milliseconds since 1970.
    pub checked_at: Option<u64>,
    pub can_install: bool,
    pub channel: Channel,
    /// What [`Updater::go_back`] installs: the channel's latest version, older than the running one.
    pub go_back_version: Option<String>,
    pub releases_url: String,
}

pub type Listener = Box<dyn Fn(&Info) + Send + Sync>;

struct Shared {
    state: State,
    channel: Channel,
    /// Goes up when the channel changes: a check started before no longer has any effect.
    round: u64,
    channel_changed_at: Option<Instant>,
    go_back: Option<release::Release>,
    checked_at: Option<u64>,
    current_notes: Option<String>,
    archive: Option<PathBuf>,
    is_busy: bool,
}

pub struct Updater {
    program: Program,
    current: &'static str,
    shared: Mutex<Shared>,
    listener: Mutex<Option<Listener>>,
}

impl Updater {
    /// `current`: the running version (`env!("CARGO_PKG_VERSION")`).
    pub fn new(program: Program, current: &'static str) -> Arc<Self> {
        Arc::new(Self {
            program,
            current,
            shared: Mutex::new(Shared {
                state: State::Idle,
                channel: Channel::of(current),
                round: 0,
                channel_changed_at: None,
                go_back: None,
                checked_at: None,
                current_notes: notes::load(&notes::dir(), current),
                archive: None,
                is_busy: false,
            }),
            listener: Mutex::new(None),
        })
    }

    /// Called on every state change, from the update thread.
    pub fn set_listener(&self, listener: Listener) {
        *self.listener.lock().unwrap_or_else(|e| e.into_inner()) = Some(listener);
    }

    pub fn info(&self) -> Info {
        let shared = self.shared();
        Info {
            state: shared.state.clone(),
            current: self.current,
            current_notes: shared.current_notes.clone(),
            checked_at: shared.checked_at,
            can_install: self.can_install(),
            channel: shared.channel,
            go_back_version: shared.go_back.as_ref().map(|release| release.version.clone()),
            releases_url: format!("https://github.com/{REPO}/releases"),
        }
    }

    pub fn state(&self) -> State {
        self.shared().state.clone()
    }

    pub fn channel(&self) -> Channel {
        self.shared().channel
    }

    /// Forgets the update found on the previous channel, even downloaded or still downloading.
    /// `false`: too late, it is being installed.
    pub fn set_channel(&self, channel: Channel) -> bool {
        {
            let mut shared = self.shared();
            if shared.channel == channel {
                return true;
            }
            if matches!(shared.state, State::Installing { .. }) {
                return false;
            }
            log::info!("Update channel changed from {:?} to {channel:?}", shared.channel);
            shared.channel = channel;
            shared.round += 1;
            shared.channel_changed_at = Some(Instant::now());
            shared.state = State::Idle;
            shared.archive = None;
            shared.go_back = None;
            shared.is_busy = false;
        }
        self.notify();
        true
    }

    /// An update is ready and may install without anyone asking.
    pub fn can_auto_install(&self) -> bool {
        let shared = self.shared();
        matches!(shared.state, State::Ready { .. })
            && shared.channel_changed_at.is_none_or(|changed_at| changed_at.elapsed() >= CHANNEL_DELAY)
    }

    /// Shortly after startup, then every six hours.
    pub fn start_auto_check(self: &Arc<Self>) {
        let updater = self.clone();
        let _ = std::thread::Builder::new().name("miroar-update".into()).spawn(move || {
            std::thread::sleep(FIRST_CHECK);
            loop {
                updater.check();
                std::thread::sleep(CHECK_EVERY);
            }
        });
    }

    /// Looks on the new channel right after [`Updater::set_channel`].
    pub fn switch_channel(self: &Arc<Self>, channel: Channel) -> bool {
        let is_set = self.set_channel(channel);
        if is_set {
            self.check_in_background();
        }
        is_set
    }

    pub fn check_in_background(self: &Arc<Self>) {
        let updater = self.clone();
        let _ = std::thread::Builder::new().name("miroar-update-check".into()).spawn(move || updater.check());
    }

    /// Downloads the older version of [`Info::go_back_version`]: it is then ready, like an update.
    /// `false`: the channel changed meanwhile, nothing is to be installed anymore.
    pub fn go_back(&self) -> Result<bool, Error> {
        let Some((round, release)) = self.begin_go_back()? else {
            return Ok(true);
        };
        self.fetch_release(round, release);
        let shared = self.shared();
        match shared.state {
            _ if shared.round != round => Ok(false),
            State::Ready { .. } => Ok(true),
            _ => Err(Error::new(ErrorKind::DownloadFailed, "the older version could not be downloaded")),
        }
    }

    /// Installs the ready version; returns the path to relaunch (executable or `.app` bundle).
    /// The program must then relaunch itself, or simply quit.
    pub fn install(&self) -> Result<PathBuf, Error> {
        let (archive, version) = self.take_ready()?;
        log::info!("Installing version {version:?}");
        let work = self.work_dir().join("extract");
        install::install(self.program, &archive, &work).map_err(|message| {
            log::error!("Cannot install version {version:?}: {message}");
            let error = Error::new(ErrorKind::InstallFailed, message);
            self.set_state(State::Failed { error: error.clone() });
            error
        })
    }

    /// At startup: leftovers of a previous installation.
    pub fn cleanup(&self) {
        if let (Program::Executable { .. }, Some(exe)) = (self.program, self.program.target()) {
            let _ = std::fs::remove_file(install::old_path(&exe));
        }
        let _ = std::fs::remove_dir_all(self.work_dir());
        notes::remove_others(&notes::dir(), self.current);
    }

    fn shared(&self) -> MutexGuard<'_, Shared> {
        self.shared.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn can_install(&self) -> bool {
        self.program.asset().is_some() && self.program.target().is_some()
    }

    fn work_dir(&self) -> PathBuf {
        let name = self.program.asset().unwrap_or("manual").trim_end_matches(".zip");
        dirs::cache_dir().unwrap_or_else(std::env::temp_dir).join("Miroar").join("update").join(name)
    }

    fn set_state(&self, state: State) {
        self.shared().state = state;
        self.notify();
    }

    /// Applies `change` unless the channel changed since `round`; `false`: the check must stop.
    fn advance(&self, round: u64, change: impl FnOnce(&mut Shared)) -> bool {
        {
            let mut shared = self.shared();
            if shared.round != round {
                return false;
            }
            change(&mut shared);
        }
        self.notify();
        true
    }

    fn finish(&self, round: u64, state: State) {
        self.advance(round, |shared| {
            shared.state = state;
            shared.is_busy = false;
        });
    }

    fn notify(&self) {
        let info = self.info();
        if let Some(listener) = self.listener.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            listener(&info);
        }
    }

    /// The round and channel of the check; `None`: already running, or already ready.
    fn begin_check(&self) -> Option<(u64, Channel)> {
        let mut shared = self.shared();
        if shared.is_busy || matches!(shared.state, State::Ready { .. } | State::Installing { .. }) {
            return None;
        }
        shared.is_busy = true;
        shared.state = State::Checking;
        Some((shared.round, shared.channel))
    }

    /// `None`: already downloaded.
    fn begin_go_back(&self) -> Result<Option<(u64, release::Release)>, Error> {
        let mut shared = self.shared();
        if matches!(shared.state, State::Ready { .. }) && shared.go_back.is_some() {
            return Ok(None);
        }
        match shared.go_back.clone() {
            Some(release) if !shared.is_busy => {
                shared.is_busy = true;
                Ok(Some((shared.round, release)))
            }
            _ => Err(Error::new(ErrorKind::NothingToInstall, "no older version to go back to")),
        }
    }

    fn check(&self) {
        let Some((round, channel)) = self.begin_check() else {
            return;
        };
        self.notify();
        let answer = self.find_release(channel);
        let current_notes = answer.as_ref().ok().and_then(|answer| answer.current_notes.clone());
        if let Some(notes) = &current_notes {
            notes::save(&notes::dir(), self.current, notes);
        }
        let is_current = self.advance(round, |shared| {
            shared.checked_at = Some(now_ms());
            shared.current_notes = current_notes.or(shared.current_notes.take());
        });
        if !is_current {
            return;
        }
        match answer.map(|answer| answer.found) {
            Ok(release::Found::Newer(release)) => {
                self.set_go_back(round, None);
                self.fetch_release(round, release);
            }
            Ok(release::Found::GoBack(release)) => {
                self.set_go_back(round, Some(release));
                self.finish(round, State::UpToDate);
            }
            Ok(release::Found::Nothing) => self.finish(round, State::UpToDate),
            Err(error) => {
                log::warn!("Update check failed: {error}");
                self.finish(round, State::Failed { error });
            }
        }
    }

    fn set_go_back(&self, round: u64, release: Option<release::Release>) {
        self.advance(round, |shared| shared.go_back = release);
    }

    fn user_agent(&self) -> String {
        format!("Miroar/{}", self.current)
    }

    fn find_release(&self, channel: Channel) -> Result<release::Answer, Error> {
        let url = format!("https://api.github.com/repos/{REPO}/releases?per_page=100");
        let json = fetch::text(&url, &self.user_agent())?;
        release::parse(&json, self.current, channel, self.program.asset())
    }

    fn fetch_release(&self, round: u64, release: release::Release) {
        log::info!("Version {:?} found for the channel", release.version);
        let available = State::Available {
            version: release.version.clone(),
            notes: release.notes.clone(),
            url: release.url.clone(),
        };
        let Some(archive) = release.archive.clone().filter(|_| self.can_install()) else {
            return self.finish(round, available);
        };
        match self.download(round, &release, &archive) {
            Ok(path) => {
                log::info!("Version {:?} downloaded and verified, ready to install", release.version);
                // Its first start shows them at once, even offline
                notes::save(&notes::dir(), &release.version, &release.notes);
                self.set_ready(round, path, release);
            }
            Err(error) => {
                log::warn!("Update download failed: {error}");
                self.finish(round, available);
            }
        }
    }

    fn set_ready(&self, round: u64, archive: PathBuf, release: release::Release) {
        self.advance(round, |shared| {
            shared.archive = Some(archive);
            shared.state = State::Ready { version: release.version, notes: release.notes, url: release.url };
            shared.is_busy = false;
        });
    }

    fn download(&self, round: u64, release: &release::Release, archive: &release::GhAsset) -> Result<PathBuf, Error> {
        // One folder per round: a cancelled download may still hold its file for a moment
        let dir = self.work_dir().join(round.to_string());
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).map_err(|error| Error::new(ErrorKind::DownloadFailed, error))?;
        let expected = self.expected_checksum(release, &archive.name)?;
        let path = dir.join(&archive.name);
        let progress = |done| {
            let total = archive.size;
            let (version, notes) = (release.version.clone(), release.notes.clone());
            self.advance(round, |shared| shared.state = State::Downloading { version, notes, done, total })
        };
        fetch::file(release_url(archive)?, &path, &self.user_agent(), progress)?;
        verify(&path, archive.size, &expected)?;
        Ok(path)
    }

    /// An archive without its checksum is never installed: the update would run unverified code.
    fn expected_checksum(&self, release: &release::Release, name: &str) -> Result<String, Error> {
        let Some(sums) = &release.sums else {
            return Err(Error::new(ErrorKind::ChecksumMismatch, format!("no {} file in the release", release::SUMS)));
        };
        let text = fetch::text(release_url(sums)?, &self.user_agent())?;
        release::checksum_for(&text, name).ok_or_else(|| {
            Error::new(ErrorKind::ChecksumMismatch, format!("{}: no checksum for {name}", release::SUMS))
        })
    }

    fn take_ready(&self) -> Result<(PathBuf, String), Error> {
        let (archive, version) = {
            let mut shared = self.shared();
            let (Some(archive), State::Ready { version, .. }) = (shared.archive.take(), shared.state.clone()) else {
                return Err(Error::new(ErrorKind::NothingToInstall, "no update ready"));
            };
            shared.state = State::Installing { version: version.clone() };
            (archive, version)
        };
        self.notify();
        Ok((archive, version))
    }
}

/// Only this repository's release assets are downloaded, whatever the API answered.
fn release_url(asset: &release::GhAsset) -> Result<&str, Error> {
    let url = asset.browser_download_url.as_str();
    if url.starts_with(&format!("https://github.com/{REPO}/releases/download/")) {
        Ok(url)
    } else {
        Err(Error::new(ErrorKind::InvalidResponse, format!("unexpected download address {url:?}")))
    }
}

fn verify(path: &Path, size: u64, expected: &str) -> Result<(), Error> {
    let data = std::fs::read(path).map_err(|error| Error::new(ErrorKind::DownloadFailed, error))?;
    if data.len() as u64 != size {
        let message = format!("{} bytes instead of {size}", data.len());
        return Err(Error::new(ErrorKind::DownloadFailed, message));
    }
    if release::hex(&Sha256::digest(&data)) != expected {
        let _ = std::fs::remove_file(path);
        return Err(Error::new(ErrorKind::ChecksumMismatch, path.display()));
    }
    Ok(())
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archive_is_checked_by_size_and_checksum() {
        let path = std::env::temp_dir().join(format!("miroar-update-verify-{}", std::process::id()));
        std::fs::write(&path, b"abc").unwrap();
        let good = release::hex(&Sha256::digest(b"abc"));
        assert_eq!(verify(&path, 4, &good).unwrap_err().kind, ErrorKind::DownloadFailed);
        verify(&path, 3, &good).unwrap();
        assert_eq!(verify(&path, 3, &"0".repeat(64)).unwrap_err().kind, ErrorKind::ChecksumMismatch);
        assert!(!path.exists());
    }

    #[test]
    fn only_this_repository_releases_are_downloaded() {
        let asset = |url: &str| release::GhAsset { name: "a.zip".into(), size: 1, browser_download_url: url.into() };
        let ours = format!("https://github.com/{REPO}/releases/download/0.2.0/a.zip");
        assert_eq!(release_url(&asset(&ours)).unwrap(), ours);
        for other in
            ["https://github.com/someone/else/releases/download/0.2.0/a.zip", "http://github.com/x", "https://x/a.zip"]
        {
            assert_eq!(release_url(&asset(other)).unwrap_err().kind, ErrorKind::InvalidResponse);
        }
    }

    #[test]
    fn nothing_to_install_before_a_download() {
        let updater = Updater::new(Program::Manual, "0.1.0");
        assert_eq!(updater.install().unwrap_err().kind, ErrorKind::NothingToInstall);
        assert_eq!(updater.state(), State::Idle);
    }

    fn beta() -> release::Release {
        release::Release {
            version: "0.12.0-beta.1".into(),
            notes: String::new(),
            url: String::new(),
            archive: None,
            sums: None,
        }
    }

    #[test]
    fn a_ready_beta_is_forgotten_back_on_stable() {
        let updater = Updater::new(Program::Manual, "0.11.0");
        assert!(updater.set_channel(Channel::Beta));
        let (round, channel) = updater.begin_check().unwrap();
        assert_eq!(channel, Channel::Beta);
        updater.set_ready(round, "beta.zip".into(), beta());
        assert!(matches!(updater.state(), State::Ready { .. }));
        assert!(updater.set_channel(Channel::Stable));
        assert_eq!(updater.state(), State::Idle);
        assert_eq!(updater.install().unwrap_err().kind, ErrorKind::NothingToInstall);
    }

    #[test]
    fn a_beta_still_downloading_stops_back_on_stable() {
        let updater = Updater::new(Program::Manual, "0.11.0");
        updater.set_channel(Channel::Beta);
        let (round, _) = updater.begin_check().unwrap();
        assert!(updater.advance(round, |_| ()));
        updater.set_channel(Channel::Stable);
        assert!(!updater.advance(round, |_| ()));
        let next = updater.begin_check().unwrap();
        assert_eq!(next.1, Channel::Stable);
        updater.set_ready(round, "beta.zip".into(), beta());
        updater.finish(round, State::UpToDate);
        assert_eq!(updater.state(), State::Checking);
        assert_eq!(updater.install().unwrap_err().kind, ErrorKind::NothingToInstall);
    }

    #[test]
    fn a_new_channel_does_not_install_by_itself_at_once() {
        let updater = Updater::new(Program::Manual, "0.11.0");
        let (round, _) = updater.begin_check().unwrap();
        updater.set_ready(round, "stable.zip".into(), beta());
        assert!(updater.can_auto_install());
        updater.set_channel(Channel::Beta);
        let (round, _) = updater.begin_check().unwrap();
        updater.set_ready(round, "beta.zip".into(), beta());
        assert!(!updater.can_auto_install());
        updater.shared().channel_changed_at = Instant::now().checked_sub(CHANNEL_DELAY);
        assert!(updater.can_auto_install());
    }

    #[test]
    fn the_channel_no_longer_changes_during_an_install() {
        let updater = Updater::new(Program::Manual, "0.11.0");
        let (round, _) = updater.begin_check().unwrap();
        updater.set_ready(round, "next.zip".into(), beta());
        updater.take_ready().unwrap();
        assert!(!updater.set_channel(Channel::Beta));
        assert_eq!(updater.channel(), Channel::Stable);
    }

    #[test]
    fn going_back_waits_for_a_click_and_ends_with_the_channel() {
        let updater = Updater::new(Program::Manual, "0.12.0-beta.1");
        updater.set_channel(Channel::Stable);
        assert_eq!(updater.go_back().unwrap_err().kind, ErrorKind::NothingToInstall);
        let (round, _) = updater.begin_check().unwrap();
        let stable = release::Release { version: "0.11.0".into(), ..beta() };
        updater.set_go_back(round, Some(stable.clone()));
        updater.finish(round, State::UpToDate);
        assert_eq!(updater.info().go_back_version.as_deref(), Some("0.11.0"));
        assert!(!updater.can_auto_install());

        let (round, release) = updater.begin_go_back().unwrap().unwrap();
        assert_eq!(updater.go_back().unwrap_err().kind, ErrorKind::NothingToInstall, "already downloading");
        updater.set_ready(round, "stable.zip".into(), release);
        assert_eq!(updater.go_back(), Ok(true));
        updater.set_channel(Channel::Beta);
        assert_eq!(updater.info().go_back_version, None);
        assert_eq!(updater.install().unwrap_err().kind, ErrorKind::NothingToInstall);
    }

    #[test]
    fn info_is_flat_for_the_interface() {
        let updater = Updater::new(Program::Manual, "0.1.0");
        let json = serde_json::to_value(updater.info()).unwrap();
        assert_eq!(json["state"], "idle");
        assert_eq!(json["current"], "0.1.0");
        assert_eq!(json["canInstall"], false);
    }
}
