//! The window's side of `agent_api`: when the host starts with Windows, the window only shows and
//! drives the agent, and relays its events as those of a host of its own.

use std::path::PathBuf;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use miroar_server::config::HostPaths;
use miroar_server::control::HostEvents;
use tauri::{AppHandle, Manager};

use super::agent_api::{self, Reply, Request};
use super::{HIDDEN_ARG, WindowEvents, boot};
use crate::commands::CommandError;
use crate::update;

const RECONNECT_DELAY: Duration = Duration::from_secs(2);

pub struct AgentLink {
    path: PathBuf,
}

impl AgentLink {
    pub fn new() -> Self {
        Self { path: HostPaths::machine().api }
    }

    /// `Err`: the agent does not answer (service stopped, or starting).
    pub fn call(&self, request: &Request) -> Result<Reply, String> {
        agent_api::call(&self.path, request)
    }

    /// A reply other than `Done` becomes a command error.
    pub fn run(&self, request: &Request) -> Result<(), CommandError> {
        match self.call(request) {
            Ok(Reply::Done) => Ok(()),
            Ok(Reply::Failed { kind, message }) => Err(CommandError::new(kind, message)),
            Ok(other) => Err(CommandError::new("unknown", format!("unexpected reply {other:?}"))),
            Err(error) => Err(CommandError::new("serviceUnreachable", error)),
        }
    }

    /// Relays the agent's events, and follows it when it starts again (update, new session).
    pub fn start_events(&self, app: AppHandle, events: Arc<WindowEvents>) {
        let path = self.path.clone();
        let _ = thread::Builder::new().name("miroar-agent-events".into()).spawn(move || {
            let mut is_reachable = true;
            loop {
                match agent_api::subscribe(&path) {
                    Ok(stream) => {
                        log::info!("Connected to the host started with Windows");
                        is_reachable = true;
                        follow_version(&app, &path);
                        events.status_changed();
                        stream.for_each(|event| events.deliver(event));
                        log::info!("The host started with Windows went away");
                        events.status_changed();
                    }
                    Err(error) if is_reachable => {
                        log::warn!("Cannot reach the host started with Windows: {error}");
                        is_reachable = false;
                        events.status_changed();
                    }
                    Err(_) => {}
                }
                thread::sleep(RECONNECT_DELAY);
            }
        });
    }
}

/// The agent updated itself: the window starts again from the installed executable, in the
/// same version. Not from the path in the reply: another program could answer on the agent's port.
fn follow_version(app: &AppHandle, path: &std::path::Path) {
    let Ok(Reply::Hello { version, .. }) = agent_api::call(path, &Request::Hello) else {
        return;
    };
    if version != env!("CARGO_PKG_VERSION") {
        let exe = boot::installed_exe();
        log::info!("The host is now {version}: starting the window again from {}", exe.display());
        let is_visible = app.get_webview_window("main").and_then(|window| window.is_visible().ok());
        let args = if is_visible == Some(true) { vec![] } else { vec![HIDDEN_ARG.into()] };
        update::relaunch(app, exe, args);
    }
}
