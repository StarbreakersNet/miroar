//! The start with Windows (see miroar-server's `windows::boot`): what Windows and the UAC prompt
//! run (`--service`, `--agent`, `--install-service`, `--uninstall-service`, `--remove-service`),
//! and what Miroar's uninstaller runs (`--prepare-uninstall`). Elsewhere than on Windows, only the
//! agent runs, by hand, for development.

use std::path::{Path, PathBuf};

pub use miroar_server::boot_args::{AGENT_ARG, SERVICE_ARG};

use super::{agent, start_mode};

/// What `std::process::exit` takes: see `boot_args::AGENT_UPDATED`.
pub const AGENT_UPDATED: i32 = miroar_server::boot_args::AGENT_UPDATED as i32;
pub const INSTALL_ARG: &str = "--install-service";
pub const UNINSTALL_ARG: &str = "--uninstall-service";
/// Like `--uninstall-service`, when Miroar itself is being removed.
pub const REMOVE_ARG: &str = "--remove-service";
pub const PREPARE_UNINSTALL_ARG: &str = "--prepare-uninstall";
/// Not 0, which a version that does not know `--prepare-uninstall` returns: it starts the app.
/// Read by `installer/hooks.nsh`.
const UNINSTALL_READY: i32 = 76;
/// Where the commands run as administrator write why they failed, in their folder.
pub const RESULT_FILE: &str = "result.txt";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Service,
    Agent,
    /// The folder the window prepared (see `start_mode`).
    Install(PathBuf),
    Uninstall(PathBuf),
    Remove(PathBuf),
    PrepareUninstall,
}

/// Returns the process's exit code.
pub fn run(command: &Command) -> i32 {
    match command {
        Command::Agent => agent::run(),
        Command::Service => run_service(),
        Command::Install(staging) => run_admin(staging, install),
        Command::Uninstall(staging) => run_admin(staging, uninstall),
        Command::Remove(staging) => run_admin(staging, remove),
        Command::PrepareUninstall => prepare_uninstall(),
    }
}

fn prepare_uninstall() -> i32 {
    miroar_logging::init(miroar_logging::Side::Host, miroar_logging::default_dir());
    let code = match start_mode::leave_for_uninstall() {
        Ok(()) => UNINSTALL_READY,
        Err(error) => {
            log::error!("Cannot prepare the uninstall: {error:?}");
            1
        }
    };
    miroar_logging::flush();
    code
}

/// The reason of a failure goes to the window, which cannot read the output of an elevated process.
fn run_admin(staging: &Path, action: fn(&Path) -> Result<(), String>) -> i32 {
    miroar_logging::init(miroar_logging::Side::Host, None);
    match action(staging) {
        Ok(()) => 0,
        Err(error) => {
            log::error!("{error}");
            let _ = std::fs::write(staging.join(RESULT_FILE), &error);
            1
        }
    }
}

#[cfg(windows)]
pub use self::windows::*;

#[cfg(windows)]
mod windows {
    use std::path::{Path, PathBuf};

    use miroar_logging::Side;
    use miroar_server::config::HostPaths;
    use miroar_server::windows::boot;

    pub fn run_service() -> i32 {
        miroar_logging::init(Side::Service, HostPaths::machine().logs);
        let code = match boot::run_service() {
            Ok(()) => 0,
            Err(error) => {
                log::error!("Not started by Windows as a service: {error}");
                1
            }
        };
        miroar_logging::flush();
        code
    }

    pub fn install(staging: &Path) -> Result<(), String> {
        boot::install(staging)
    }

    pub fn uninstall(staging: &Path) -> Result<(), String> {
        boot::uninstall(staging)
    }

    pub fn remove(staging: &Path) -> Result<(), String> {
        boot::remove(staging)
    }

    pub fn is_installed() -> bool {
        boot::is_installed()
    }

    pub fn installed_exe() -> PathBuf {
        boot::installed_exe()
    }

    pub fn wait_for_stop() {
        boot::wait_for_stop();
    }
}

#[cfg(not(windows))]
pub use self::elsewhere::*;

#[cfg(not(windows))]
mod elsewhere {
    use std::path::{Path, PathBuf};

    const ONLY_WINDOWS: &str = "the start with Windows only exists on Windows";

    pub fn run_service() -> i32 {
        log::error!("{ONLY_WINDOWS}");
        1
    }

    pub fn install(_staging: &Path) -> Result<(), String> {
        Err(ONLY_WINDOWS.to_owned())
    }

    pub fn uninstall(_staging: &Path) -> Result<(), String> {
        Err(ONLY_WINDOWS.to_owned())
    }

    pub fn remove(_staging: &Path) -> Result<(), String> {
        Err(ONLY_WINDOWS.to_owned())
    }

    /// `MIROAR_AGENT=1` in development: the window drives an agent started by hand (`miroar --agent`).
    pub fn is_installed() -> bool {
        cfg!(debug_assertions) && std::env::var_os("MIROAR_AGENT").is_some()
    }

    pub fn installed_exe() -> PathBuf {
        std::env::current_exe().unwrap_or_default()
    }

    pub fn wait_for_stop() {
        loop {
            std::thread::park();
        }
    }
}
