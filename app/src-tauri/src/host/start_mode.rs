//! When the host starts: never, at sign-in (the window's own host, see `autostart`), or with
//! Windows, before any sign-in (the service's agent, see `boot`). Moving to or from the start with
//! Windows asks for administrator rights once, moves the settings and pairings, then the app
//! starts again: the host changes process.

use std::fs;
use std::path::{Path, PathBuf};

use miroar_server::config::HostPaths;
use miroar_server::store::{Sealing, ServerStore, hex};
use serde::{Deserialize, Serialize};

use super::{autostart, boot, installation};
use crate::commands::CommandError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StartMode {
    Off,
    SignIn,
    Boot,
}

pub fn current() -> StartMode {
    if boot::is_installed() {
        StartMode::Boot
    } else if autostart::is_enabled().unwrap_or_else(|error| {
        log::warn!("Cannot read the start at sign-in: {error}");
        false
    }) {
        StartMode::SignIn
    } else {
        StartMode::Off
    }
}

/// `Some`: the executable to start, as the app quits.
pub fn change(from: StartMode, to: StartMode) -> Result<Option<PathBuf>, CommandError> {
    log::info!("Start of the host: {from:?} -> {to:?}");
    match (from, to) {
        (from, to) if from == to => Ok(None),
        (_, StartMode::Boot) => enable_boot().map(Some),
        (StartMode::Boot, to) => disable_boot(to).map(Some),
        (_, to) => set_start_at_login(to == StartMode::SignIn).map(|()| None),
    }
}

fn set_start_at_login(is_enabled: bool) -> Result<(), CommandError> {
    autostart::set_enabled(is_enabled).map_err(|error| CommandError::new("startAtLoginFailed", error))
}

/// The window then starts at sign-in from Program Files, as a window for the agent.
fn enable_boot() -> Result<PathBuf, CommandError> {
    let user = user_paths()?;
    let staging = Staging::create()?;
    copy_config(&user.config, &staging.path().join("host.toml"))?;
    ServerStore::copy(&user.store, &staging.path().join("server.json"), Sealing::Machine).map_err(boot_failed)?;
    staging.run_elevated(boot::INSTALL_ARG)?;
    let exe = boot::installed_exe();
    autostart::enable(&exe).map_err(|error| CommandError::new("startAtLoginFailed", error))?;
    Ok(exe)
}

/// The window's own host updates itself, so it leaves Program Files, which Windows then empties.
fn disable_boot(to: StartMode) -> Result<PathBuf, CommandError> {
    remove_service(boot::UNINSTALL_ARG)?;
    let exe = user_executable()?;
    match to {
        StartMode::SignIn => autostart::enable(&exe).map_err(|error| CommandError::new("startAtLoginFailed", error))?,
        _ => set_start_at_login(false)?,
    }
    Ok(exe)
}

/// The settings and pairings are the user's again, for a later install.
pub fn leave_for_uninstall() -> Result<(), CommandError> {
    if boot::is_installed() { remove_service(boot::REMOVE_ARG) } else { Ok(()) }
}

fn remove_service(command: &str) -> Result<(), CommandError> {
    let user = user_paths()?;
    let staging = Staging::create()?;
    staging.run_elevated(command)?;
    copy_config(&staging.path().join("host.toml"), &user.config)?;
    ServerStore::copy(&staging.path().join("server.json"), &user.store, Sealing::User).map_err(boot_failed)
}

/// This executable, or its copy in the user's folders when it runs from Program Files: where the
/// installer put Miroar, so that its shortcuts and its uninstaller go on with this version.
fn user_executable() -> Result<PathBuf, CommandError> {
    let current = std::env::current_exe().map_err(boot_failed)?;
    if fs::canonicalize(&current).ok() != fs::canonicalize(boot::installed_exe()).ok() {
        return Ok(current);
    }
    let target = match installation::exe() {
        Some(exe) => exe,
        None => {
            let dir = std::env::var_os("LOCALAPPDATA").ok_or_else(|| boot_failed("no LOCALAPPDATA folder"))?;
            PathBuf::from(dir).join("Programs").join("Miroar").join("miroar.exe")
        }
    };
    copy_config(&current, &target)?;
    Ok(target)
}

fn user_paths() -> Result<HostPaths, CommandError> {
    HostPaths::user().ok_or_else(|| boot_failed("no settings folder"))
}

fn copy_config(from: &Path, to: &Path) -> Result<(), CommandError> {
    if !from.exists() {
        return Ok(());
    }
    to.parent().map_or(Ok(()), fs::create_dir_all).and_then(|()| fs::copy(from, to)).map(drop).map_err(boot_failed)
}

fn boot_failed(error: impl ToString) -> CommandError {
    CommandError::new("bootFailed", error)
}

/// A folder of the user's that the elevated process reads and fills; removed after use.
struct Staging(PathBuf);

impl Staging {
    fn create() -> Result<Self, CommandError> {
        let random = hex(&miroar_client_core::protocol::crypto::random_bytes::<8>());
        let path = std::env::temp_dir().join(format!("miroar-boot-{random}"));
        fs::create_dir_all(&path).map_err(boot_failed)?;
        Ok(Self(path))
    }

    fn path(&self) -> &Path {
        &self.0
    }

    fn run_elevated(&self, command: &str) -> Result<(), CommandError> {
        let code = elevate(command, &self.0)?;
        if code == 0 {
            return Ok(());
        }
        let reason = fs::read_to_string(self.0.join(boot::RESULT_FILE)).unwrap_or_else(|_| format!("exit code {code}"));
        Err(boot_failed(reason))
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[cfg(windows)]
fn elevate(command: &str, staging: &Path) -> Result<u32, CommandError> {
    use miroar_server::windows::boot::{ElevationError, run_elevated};

    let parameters = format!("{command} \"{}\"", staging.display());
    run_elevated(parameters.as_ref()).map_err(|error| match error {
        ElevationError::Cancelled => CommandError::new("elevationCancelled", "cancelled in the UAC prompt"),
        ElevationError::Failed(message) => boot_failed(message),
    })
}

#[cfg(not(windows))]
fn elevate(_command: &str, _staging: &Path) -> Result<u32, CommandError> {
    Err(boot_failed("the start with Windows only exists on Windows"))
}
