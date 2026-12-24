//! Turns the start with Windows on or off, as administrator (see `run_elevated`). The executable
//! is copied to Program Files first: the system must never run a file that a user's program could
//! replace. The settings and pairings move through `staging`, a folder of the signed-in user,
//! which the app fills before and reads after (secrets sealed for the computer, see `Sealing`).

use std::ffi::OsString;
use std::fs;
use std::os::windows::ffi::OsStringExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::MAX_PATH;
use windows::Win32::Storage::FileSystem::{MOVEFILE_DELAY_UNTIL_REBOOT, MoveFileExW};
use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows::core::{HSTRING, PCWSTR};
use windows_service::service::{
    Service, ServiceAccess, ServiceAction, ServiceActionType, ServiceErrorControl, ServiceFailureActions,
    ServiceFailureResetPeriod, ServiceInfo, ServiceStartType, ServiceState, ServiceType,
};
use windows_service::service_manager::{ServiceManager, ServiceManagerAccess};

use super::SERVICE_NAME;
use super::acl::{self, PRIVATE_DIR, SHARED_DIR};
use crate::boot_args::SERVICE_ARG;
use crate::config::{HostPaths, machine_dir};

const DISPLAY_NAME: &str = "Miroar host";
const DESCRIPTION: &str = "Shares this computer's screen with Miroar clients, from the sign-in screen on";
const FIREWALL_RULE: &str = "Miroar host";
const STOP_TIMEOUT: Duration = Duration::from_secs(20);
const RESTART_DELAY: Duration = Duration::from_secs(2);
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// The files that move between the user's folder and the computer's.
const MOVED: [&str; 2] = ["host.toml", "server.json"];

/// `%ProgramFiles%\Miroar\miroar.exe`.
pub fn installed_exe() -> PathBuf {
    std::env::var_os("ProgramFiles")
        .map_or_else(|| PathBuf::from(r"C:\Program Files"), PathBuf::from)
        .join("Miroar")
        .join("miroar.exe")
}

/// Readable by any user: Windows lets signed-in users query services.
pub fn is_installed() -> bool {
    ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CONNECT)
        .and_then(|manager| manager.open_service(SERVICE_NAME, ServiceAccess::QUERY_STATUS))
        .is_ok()
}

pub fn install(staging: &Path) -> Result<(), String> {
    let manager = ServiceManager::local_computer(
        None::<&str>,
        ServiceManagerAccess::CONNECT | ServiceManagerAccess::CREATE_SERVICE,
    )
    .map_err(|error| format!("service manager: {error}"))?;
    if let Ok(service) = manager.open_service(SERVICE_NAME, service_access()) {
        stop(&service)?;
    }
    let exe = copy_executable()?;
    claim_machine_dir()?;
    prepare_machine_dir()?;
    for name in MOVED {
        copy_if_present(&staging.join(name), &machine_dir().join(name))?;
    }
    allow_in_firewall(&exe)?;
    let service = create_or_update(&manager, &exe)?;
    service.start::<&str>(&[]).map_err(|error| format!("start: {error}"))?;
    log::info!("Start with Windows turned on: {}", exe.display());
    Ok(())
}

/// The computer's settings and pairings go back to `staging`, then are removed: the user's host
/// takes over, from a copy of the executable in the user's folders (see the app's `start_mode`).
pub fn uninstall(staging: &Path) -> Result<(), String> {
    let manager = ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CONNECT)
        .map_err(|error| format!("service manager: {error}"))?;
    if let Ok(service) = manager.open_service(SERVICE_NAME, service_access()) {
        stop(&service)?;
        service.delete().map_err(|error| format!("delete: {error}"))?;
    }
    let paths = HostPaths::machine();
    for name in MOVED {
        copy_if_present(&machine_dir().join(name), &staging.join(name))?;
        let _ = fs::remove_file(machine_dir().join(name));
    }
    let _ = fs::remove_file(paths.api);
    remove_from_firewall();
    remove_at_restart(&installed_exe());
    log::info!("Start with Windows turned off");
    Ok(())
}

/// Like `uninstall`, for an app about to be removed: the computer keeps nothing, not even the logs.
pub fn remove(staging: &Path) -> Result<(), String> {
    uninstall(staging)?;
    let dir = machine_dir();
    if acl::is_trusted_dir(&dir)
        && let Err(error) = fs::remove_dir_all(&dir)
    {
        log::warn!("Cannot remove {}: {error}", dir.display());
    }
    Ok(())
}

/// The window may still run from Program Files: its executable is renamed aside, so that turning the
/// start with Windows on again finds the place free, and Windows deletes it at the next restart.
fn remove_at_restart(exe: &Path) {
    for path in [exe.to_path_buf(), miroar_update_old_path(exe)] {
        if !path.exists() || fs::remove_file(&path).is_ok() {
            continue;
        }
        let aside = path.with_extension(format!("{}.old", std::process::id()));
        match fs::rename(&path, &aside) {
            Ok(()) => delete_at_restart(&aside),
            Err(error) => log::warn!("Cannot remove {}: {error}", path.display()),
        }
    }
    // Only an empty folder goes: not if the start with Windows was turned on again before.
    if let Some(dir) = exe.parent() {
        delete_at_restart(dir);
    }
}

fn delete_at_restart(path: &Path) {
    // SAFETY: a valid path string during the call; no destination, which means delete.
    if let Err(error) = unsafe { MoveFileExW(&HSTRING::from(path), PCWSTR::null(), MOVEFILE_DELAY_UNTIL_REBOOT) } {
        log::warn!("Cannot remove {} at the next restart: {error}", path.display());
    }
}

/// Whatever a user put in place of `%ProgramData%\Miroar` is renamed aside, never read nor written to.
fn claim_machine_dir() -> Result<(), String> {
    let dir = machine_dir();
    if acl::is_trusted_dir(&dir) {
        return Ok(());
    }
    if fs::symlink_metadata(&dir).is_ok() {
        let aside = dir.with_extension(format!("{}.old", std::process::id()));
        log::warn!("{} belongs to a user: renamed to {}", dir.display(), aside.display());
        fs::rename(&dir, &aside).map_err(|error| format!("{}: {error}", dir.display()))?;
    }
    acl::create_dir(&dir, PRIVATE_DIR)
}

/// Creates `%ProgramData%\Miroar` for the system and administrators only, and its `logs` folder,
/// which signed-in users may read. Done again by the agent, should someone have changed them.
pub fn prepare_machine_dir() -> Result<(), String> {
    let dir = machine_dir();
    let logs = dir.join("logs");
    fs::create_dir_all(&logs).map_err(|error| format!("{}: {error}", logs.display()))?;
    acl::restrict(&dir, PRIVATE_DIR)?;
    acl::restrict(&logs, SHARED_DIR)
}

fn service_access() -> ServiceAccess {
    ServiceAccess::QUERY_STATUS
        | ServiceAccess::START
        | ServiceAccess::STOP
        | ServiceAccess::CHANGE_CONFIG
        | ServiceAccess::DELETE
}

fn stop(service: &Service) -> Result<(), String> {
    let is_running =
        |service: &Service| service.query_status().is_ok_and(|status| status.current_state != ServiceState::Stopped);
    if !is_running(service) {
        return Ok(());
    }
    service.stop().map_err(|error| format!("stop: {error}"))?;
    let deadline = Instant::now() + STOP_TIMEOUT;
    while is_running(service) {
        if Instant::now() > deadline {
            return Err("the service does not stop".to_owned());
        }
        thread::sleep(Duration::from_millis(250));
    }
    Ok(())
}

/// The running executable, unless it already is the installed one. A running copy there is renamed
/// aside, as an update does.
fn copy_executable() -> Result<PathBuf, String> {
    let source = std::env::current_exe().map_err(|error| error.to_string())?;
    let target = installed_exe();
    if fs::canonicalize(&source).ok() == fs::canonicalize(&target).ok() {
        return Ok(target);
    }
    let dir = target.parent().ok_or("no Program Files folder")?;
    fs::create_dir_all(dir).map_err(|error| format!("{}: {error}", dir.display()))?;
    if target.exists() {
        let old = miroar_update_old_path(&target);
        let _ = fs::remove_file(&old);
        fs::rename(&target, &old).map_err(|error| format!("{}: {error}", target.display()))?;
    }
    fs::copy(&source, &target).map_err(|error| format!("{}: {error}", target.display()))?;
    Ok(target)
}

/// The name an update gives the replaced executable, deleted at the next start.
fn miroar_update_old_path(target: &Path) -> PathBuf {
    let mut name = target.as_os_str().to_owned();
    name.push(".old");
    PathBuf::from(name)
}

/// A new file in the target folder takes that folder's permissions.
fn copy_if_present(from: &Path, to: &Path) -> Result<(), String> {
    if !from.exists() {
        return Ok(());
    }
    fs::copy(from, to).map(drop).map_err(|error| format!("{}: {error}", to.display()))
}

/// Windows asks the user the first time a program listens; a service has no one to ask. Private
/// and domain networks only, as Windows offers by default.
fn allow_in_firewall(exe: &Path) -> Result<(), String> {
    remove_from_firewall();
    netsh(
        &[
            "add",
            "rule",
            &format!("name={FIREWALL_RULE}"),
            "dir=in",
            "action=allow",
            "enable=yes",
            "profile=private,domain",
        ],
        Some(exe),
    )
}

/// Fails when there is no such rule, which is as good.
fn remove_from_firewall() {
    let _ = netsh(&["delete", "rule", &format!("name={FIREWALL_RULE}")], None);
}

fn netsh(args: &[&str], program: Option<&Path>) -> Result<(), String> {
    // By its full path: a bare name is looked up next to this executable first, in the user's folders.
    let mut command = Command::new(system_dir()?.join("netsh.exe"));
    command.args(["advfirewall", "firewall"]).args(args).creation_flags(CREATE_NO_WINDOW);
    if let Some(program) = program {
        command.raw_arg(format!("program=\"{}\"", program.display()));
    }
    let output = command.output().map_err(|error| format!("netsh: {error}"))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(format!("firewall: {}", String::from_utf8_lossy(&output.stdout).trim()))
    }
}

fn system_dir() -> Result<PathBuf, String> {
    let mut buffer = [0u16; MAX_PATH as usize];
    // SAFETY: the buffer lives during the call, which knows its size.
    let length = unsafe { GetSystemDirectoryW(Some(&mut buffer)) } as usize;
    match buffer.get(..length) {
        Some(path) if length > 0 => Ok(PathBuf::from(OsString::from_wide(path))),
        _ => Err("no system folder".to_owned()),
    }
}

fn create_or_update(manager: &ServiceManager, exe: &Path) -> Result<Service, String> {
    let info = ServiceInfo {
        name: SERVICE_NAME.into(),
        display_name: DISPLAY_NAME.into(),
        service_type: ServiceType::OWN_PROCESS,
        start_type: ServiceStartType::AutoStart,
        error_control: ServiceErrorControl::Normal,
        executable_path: exe.to_path_buf(),
        launch_arguments: vec![OsString::from(SERVICE_ARG)],
        dependencies: Vec::new(),
        account_name: None,
        account_password: None,
    };
    let service = match manager.open_service(SERVICE_NAME, service_access()) {
        Ok(service) => {
            service.change_config(&info).map_err(|error| format!("change: {error}"))?;
            service
        }
        Err(_) => manager.create_service(&info, service_access()).map_err(|error| format!("create: {error}"))?,
    };
    let _ = service.set_description(DESCRIPTION);
    let restart = || ServiceAction { action_type: ServiceActionType::Restart, delay: RESTART_DELAY };
    service
        .update_failure_actions(ServiceFailureActions {
            reset_period: ServiceFailureResetPeriod::After(Duration::from_secs(24 * 3600)),
            reboot_msg: None,
            command: None,
            actions: Some(vec![restart(), restart(), restart()]),
        })
        .map_err(|error| format!("recovery: {error}"))?;
    service.set_failure_actions_on_non_crash_failures(true).map_err(|error| format!("recovery: {error}"))?;
    Ok(service)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn netsh_is_in_the_system_folder() {
        assert!(system_dir().unwrap().join("netsh.exe").is_file());
    }
}
