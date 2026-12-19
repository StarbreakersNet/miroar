//! The `MiroarHost` service: keeps one agent running in the session shown on the screen. At boot,
//! that is the sign-in screen's session; a user signing in there keeps it, so the agent and its
//! stream go on. Switching users moves the screen to another session: the agent starts again there.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::Security::{
    DuplicateTokenEx, SecurityImpersonation, SetTokenInformation, TOKEN_ADJUST_DEFAULT, TOKEN_ADJUST_SESSIONID,
    TOKEN_ALL_ACCESS, TOKEN_ASSIGN_PRIMARY, TOKEN_DUPLICATE, TOKEN_QUERY, TokenPrimary, TokenSessionId,
};
use windows::Win32::System::RemoteDesktop::WTSGetActiveConsoleSessionId;
use windows::Win32::System::Threading::{
    CREATE_NO_WINDOW, CreateEventW, CreateProcessAsUserW, GetCurrentProcess, GetExitCodeProcess, INFINITE, OpenEventW,
    OpenProcessToken, PROCESS_INFORMATION, ResetEvent, STARTUPINFOW, SYNCHRONIZATION_SYNCHRONIZE, SetEvent,
    TerminateProcess, WaitForSingleObject,
};
use windows::core::{HSTRING, PCWSTR, PWSTR, w};
use windows_service::service::{
    ServiceControl, ServiceControlAccept, ServiceExitCode, ServiceState, ServiceStatus, ServiceType,
};
use windows_service::service_control_handler::{self, ServiceControlHandlerResult};
use windows_service::{define_windows_service, service_dispatcher};

use super::SERVICE_NAME;
use crate::boot_args::{AGENT_ARG, AGENT_UPDATED};

const STOP_EVENT: PCWSTR = w!("Global\\MiroarAgentStop");
const POLL: Duration = Duration::from_millis(500);
const STOP_PATIENCE: Duration = Duration::from_secs(5);
/// An agent that ran this long was fine: the next failure waits the shortest delay again.
const STABLE_RUN: Duration = Duration::from_secs(60);
const MAX_DELAY: Duration = Duration::from_secs(30);
const NO_SESSION: u32 = 0xFFFF_FFFF;

define_windows_service!(ffi_service_main, service_main);

/// Called as `miroar.exe --service` by Windows only; returns when the service has stopped.
pub fn run() -> Result<(), String> {
    service_dispatcher::start(SERVICE_NAME, ffi_service_main).map_err(|error| error.to_string())
}

/// Blocks the agent until the service asks it to stop. Started by hand, it never returns.
pub fn wait_for_stop() {
    // SAFETY: a constant name; the handle stays open until the process exits.
    match unsafe { OpenEventW(SYNCHRONIZATION_SYNCHRONIZE, false, STOP_EVENT) } {
        // SAFETY: valid event handle.
        Ok(event) => drop(unsafe { WaitForSingleObject(event, INFINITE) }),
        Err(error) => {
            log::info!("Not started by the service ({error}): running until stopped");
            loop {
                std::thread::park();
            }
        }
    }
}

fn service_main(_arguments: Vec<OsString>) {
    if let Err(error) = serve() {
        log::error!("Service failed: {error}");
    }
    miroar_logging::flush();
}

fn serve() -> windows_service::Result<()> {
    let (sender, stop) = mpsc::channel();
    let status = service_control_handler::register(SERVICE_NAME, move |control| match control {
        ServiceControl::Stop | ServiceControl::Shutdown => {
            let _ = sender.send(());
            ServiceControlHandlerResult::NoError
        }
        ServiceControl::Interrogate => ServiceControlHandlerResult::NoError,
        _ => ServiceControlHandlerResult::NotImplemented,
    })?;
    status.set_service_status(service_status(ServiceState::Running, ServiceExitCode::Win32(0)))?;
    let exit_code = match Supervisor::new() {
        Ok(mut supervisor) => supervisor.run(&stop),
        Err(error) => {
            log::error!("Cannot start the host: {error}");
            ServiceExitCode::ServiceSpecific(1)
        }
    };
    status.set_service_status(service_status(ServiceState::Stopped, exit_code))
}

fn service_status(state: ServiceState, exit_code: ServiceExitCode) -> ServiceStatus {
    let controls_accepted = if state == ServiceState::Running {
        ServiceControlAccept::STOP | ServiceControlAccept::SHUTDOWN
    } else {
        ServiceControlAccept::empty()
    };
    ServiceStatus {
        service_type: ServiceType::OWN_PROCESS,
        current_state: state,
        controls_accepted,
        exit_code,
        checkpoint: 0,
        wait_hint: Duration::ZERO,
        process_id: None,
    }
}

struct Agent {
    process: HANDLE,
    session: u32,
    started_at: Instant,
}

struct Supervisor {
    exe: PathBuf,
    stop_event: HANDLE,
    agent: Option<Agent>,
    failures: u32,
    next_start: Instant,
}

impl Supervisor {
    fn new() -> Result<Self, String> {
        let exe = std::env::current_exe().map_err(|error| error.to_string())?;
        // SAFETY: a constant name; manual reset, so that the agent sees it however late it waits.
        let stop_event = unsafe { CreateEventW(None, true, false, STOP_EVENT) }.map_err(|error| error.to_string())?;
        Ok(Self { exe, stop_event, agent: None, failures: 0, next_start: Instant::now() })
    }

    fn run(&mut self, stop: &Receiver<()>) -> ServiceExitCode {
        log::info!("Service {} started", env!("CARGO_PKG_VERSION"));
        loop {
            match stop.recv_timeout(POLL) {
                Ok(()) | Err(RecvTimeoutError::Disconnected) => {
                    self.stop_agent();
                    log::info!("Service stopped");
                    return ServiceExitCode::Win32(0);
                }
                Err(RecvTimeoutError::Timeout) => {}
            }
            if self.check_agent() == Some(AGENT_UPDATED) {
                log::info!("Host updated: the service starts again with the new version");
                return ServiceExitCode::ServiceSpecific(AGENT_UPDATED);
            }
            self.follow_console();
        }
    }

    /// The exit code of an agent that just stopped.
    fn check_agent(&mut self) -> Option<u32> {
        let agent = self.agent.as_ref()?;
        // SAFETY: valid process handle.
        if unsafe { WaitForSingleObject(agent.process, 0) } != WAIT_OBJECT_0 {
            return None;
        }
        let mut code = 0;
        // SAFETY: valid process handle, closed right after.
        unsafe {
            let _ = GetExitCodeProcess(agent.process, &mut code);
            let _ = CloseHandle(agent.process);
        }
        if agent.started_at.elapsed() >= STABLE_RUN {
            self.failures = 0;
        }
        self.agent = None;
        if code != AGENT_UPDATED {
            let delay = Duration::from_secs(1 << self.failures.min(5)).min(MAX_DELAY);
            log::warn!("Host stopped with code {code}: starting it again in {} s", delay.as_secs());
            self.failures += 1;
            self.next_start = Instant::now() + delay;
        }
        Some(code)
    }

    fn follow_console(&mut self) {
        let session = active_console_session();
        if let Some(agent) = &self.agent
            && Some(agent.session) != session
        {
            log::info!("The screen moved to another session");
            self.stop_agent();
        }
        if let (None, Some(session)) = (&self.agent, session)
            && Instant::now() >= self.next_start
        {
            self.start_agent(session);
        }
    }

    fn start_agent(&mut self, session: u32) {
        // SAFETY: valid event handle.
        let _ = unsafe { ResetEvent(self.stop_event) };
        match launch_in_session(&self.exe, session) {
            Ok(process) => {
                log::info!("Host started in session {session}");
                self.agent = Some(Agent { process, session, started_at: Instant::now() });
            }
            Err(error) => {
                log::error!("Cannot start the host in session {session}: {error}");
                self.failures += 1;
                self.next_start = Instant::now() + MAX_DELAY;
            }
        }
    }

    /// Asks the agent to stop, then ends it if it is still there after a few seconds.
    fn stop_agent(&mut self) {
        let Some(agent) = self.agent.take() else {
            return;
        };
        // SAFETY: valid handles; the process handle is closed once the agent has stopped.
        unsafe {
            let _ = SetEvent(self.stop_event);
            let patience = u32::try_from(STOP_PATIENCE.as_millis()).unwrap_or(u32::MAX);
            if WaitForSingleObject(agent.process, patience) != WAIT_OBJECT_0 {
                log::warn!("Host did not stop in time: ending it");
                let _ = TerminateProcess(agent.process, 1);
            }
            let _ = CloseHandle(agent.process);
        }
    }
}

fn active_console_session() -> Option<u32> {
    // SAFETY: no argument.
    let session = unsafe { WTSGetActiveConsoleSessionId() };
    (session != NO_SESSION).then_some(session)
}

/// Starts the agent as the system, like this service, but in `session`, on its interactive desktop.
fn launch_in_session(exe: &Path, session: u32) -> windows::core::Result<HANDLE> {
    let access = TOKEN_DUPLICATE | TOKEN_QUERY | TOKEN_ASSIGN_PRIMARY | TOKEN_ADJUST_SESSIONID | TOKEN_ADJUST_DEFAULT;
    let mut own = HANDLE::default();
    // SAFETY: `own` receives a token handle of this process, closed below.
    unsafe { OpenProcessToken(GetCurrentProcess(), access, &mut own)? };
    let mut token = HANDLE::default();
    // SAFETY: `own` is a valid token; `token` receives a new primary token, closed below.
    let duplicated =
        unsafe { DuplicateTokenEx(own, TOKEN_ALL_ACCESS, None, SecurityImpersonation, TokenPrimary, &mut token) };
    // SAFETY: `own` is no longer used.
    let _ = unsafe { CloseHandle(own) };
    duplicated?;
    let result = create_process(exe, session, token);
    // SAFETY: the new process holds its own reference to the token.
    let _ = unsafe { CloseHandle(token) };
    result
}

fn create_process(exe: &Path, session: u32, token: HANDLE) -> windows::core::Result<HANDLE> {
    // SAFETY: `session` lives during the call and has the size given; the service holds SE_TCB_NAME.
    unsafe {
        SetTokenInformation(token, TokenSessionId, (&raw const session).cast(), size_of::<u32>() as u32)?;
    }
    let mut desktop: Vec<u16> = "winsta0\\default\0".encode_utf16().collect();
    let mut command_line: Vec<u16> = format!("\"{}\" {AGENT_ARG}\0", exe.display()).encode_utf16().collect();
    let startup = STARTUPINFOW {
        cb: size_of::<STARTUPINFOW>() as u32,
        lpDesktop: PWSTR(desktop.as_mut_ptr()),
        ..Default::default()
    };
    let mut info = PROCESS_INFORMATION::default();
    // SAFETY: the strings and structures live during the call; the command line is writable as required.
    unsafe {
        CreateProcessAsUserW(
            Some(token),
            &HSTRING::from(exe.as_os_str()),
            Some(PWSTR(command_line.as_mut_ptr())),
            None,
            None,
            false,
            CREATE_NO_WINDOW,
            None,
            PCWSTR::null(),
            &startup,
            &mut info,
        )?;
        let _ = CloseHandle(info.hThread);
    }
    Ok(info.hProcess)
}
