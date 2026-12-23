//! Server and client updates, like baskul: the newest GitHub release of the channel
//! is compared with the running version, its archive is downloaded in the background and
//! verified (size, then SHA-256 checksum from `SHA256SUMS`). It is then installed when
//! the program decides: client button, client closing, host without a session.
//!
//! The GitHub API is called without an account: the repository must be public.

mod fetch;
mod install;
mod release;
mod version;

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use serde::Serialize;
use sha2::{Digest, Sha256};

pub use install::{Program, relaunch};
pub use version::{Channel, Version};

pub const REPO: &str = "StarbreakersNet/miroar";
const FIRST_CHECK: Duration = Duration::from_secs(30);
const CHECK_EVERY: Duration = Duration::from_secs(6 * 3600);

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
    /// Last check, in milliseconds since 1970.
    pub checked_at: Option<u64>,
    pub can_install: bool,
    pub releases_url: String,
}

pub type Listener = Box<dyn Fn(&Info) + Send + Sync>;

struct Shared {
    state: State,
    checked_at: Option<u64>,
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
            shared: Mutex::new(Shared { state: State::Idle, checked_at: None, archive: None, is_busy: false }),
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
            checked_at: shared.checked_at,
            can_install: self.can_install(),
            releases_url: format!("https://github.com/{REPO}/releases"),
        }
    }

    pub fn state(&self) -> State {
        self.shared().state.clone()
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

    pub fn check_in_background(self: &Arc<Self>) {
        let updater = self.clone();
        let _ = std::thread::Builder::new().name("miroar-update-check".into()).spawn(move || updater.check());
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

    fn finish(&self, state: State) {
        {
            let mut shared = self.shared();
            shared.state = state;
            shared.is_busy = false;
        }
        self.notify();
    }

    fn notify(&self) {
        let info = self.info();
        if let Some(listener) = self.listener.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            listener(&info);
        }
    }

    /// Already running, or already ready: nothing to redo.
    fn begin_check(&self) -> bool {
        let mut shared = self.shared();
        if shared.is_busy || matches!(shared.state, State::Ready { .. } | State::Installing { .. }) {
            return false;
        }
        shared.is_busy = true;
        shared.state = State::Checking;
        true
    }

    fn check(&self) {
        if !self.begin_check() {
            return;
        }
        self.notify();
        let found = self.find_release();
        self.shared().checked_at = Some(now_ms());
        match found {
            Ok(Some(release)) => self.fetch_release(release),
            Ok(None) => self.finish(State::UpToDate),
            Err(error) => {
                log::warn!("Update check failed: {error}");
                self.finish(State::Failed { error });
            }
        }
    }

    fn user_agent(&self) -> String {
        format!("Miroar/{}", self.current)
    }

    fn find_release(&self) -> Result<Option<release::Release>, Error> {
        let url = format!("https://api.github.com/repos/{REPO}/releases?per_page=100");
        let json = fetch::text(&url, &self.user_agent())?;
        release::parse(&json, self.current, Channel::of(self.current), self.program.asset())
    }

    fn fetch_release(&self, release: release::Release) {
        log::info!("New version available: {:?}", release.version);
        let available = State::Available {
            version: release.version.clone(),
            notes: release.notes.clone(),
            url: release.url.clone(),
        };
        let Some(archive) = release.archive.clone().filter(|_| self.can_install()) else {
            return self.finish(available);
        };
        match self.download(&release, &archive) {
            Ok(path) => {
                log::info!("Version {:?} downloaded and verified, ready to install", release.version);
                self.shared().archive = Some(path);
                self.finish(State::Ready { version: release.version, notes: release.notes, url: release.url });
            }
            Err(error) => {
                log::warn!("Update download failed: {error}");
                self.finish(available);
            }
        }
    }

    fn download(&self, release: &release::Release, archive: &release::GhAsset) -> Result<PathBuf, Error> {
        let dir = self.work_dir();
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).map_err(|error| Error::new(ErrorKind::DownloadFailed, error))?;
        let expected = self.expected_checksum(release, &archive.name)?;
        let path = dir.join(&archive.name);
        let progress = |done| {
            let total = archive.size;
            let (version, notes) = (release.version.clone(), release.notes.clone());
            self.set_state(State::Downloading { version, notes, done, total });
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

    #[test]
    fn info_is_flat_for_the_interface() {
        let updater = Updater::new(Program::Manual, "0.1.0");
        let json = serde_json::to_value(updater.info()).unwrap();
        assert_eq!(json["state"], "idle");
        assert_eq!(json["current"], "0.1.0");
        assert_eq!(json["canInstall"], false);
    }
}
