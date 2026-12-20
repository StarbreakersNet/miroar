//! The commands the user sets for stream events (`miroar_client_core::actions`), run in the
//! background with the watched host as context. A failure shows in the stream window. The app waits
//! for them before quitting: giving control back must not be cut short.

use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::thread;
use std::time::Instant;

use miroar_client_core::actions::{self, ActionContext, ActionEvent, ActionResult, ActionTrigger, Point, TakeGate};
use miroar_client_core::hosts;
use miroar_client_core::platform::StreamView;
use miroar_client_core::store::HostEntry;
use tauri::{AppHandle, Manager, State};

use crate::commands::{CommandError, Store};
use crate::session;

#[derive(Default)]
pub struct StreamActions {
    gate: Mutex<TakeGate>,
    /// Control was taken during the current stream: its end gives it back.
    has_taken: AtomicBool,
    /// The stream being watched, as the commands see it.
    context: Mutex<Option<ActionContext>>,
    /// Where to tell a failure; weak, since the window closes once its last owner lets it go.
    view: Mutex<Option<Weak<dyn StreamView>>>,
    running: AtomicUsize,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// Runs the saved command of `event` for the host at `address`, the watched one or another.
#[tauri::command]
pub async fn test_action(event: ActionEvent, address: String, app: AppHandle) -> Result<ActionResult, CommandError> {
    let address = hosts::parse_address(&address).map_err(|error| CommandError::new("invalidAddress", error))?;
    tauri::async_runtime::spawn_blocking(move || {
        let command = app.state::<Store>().lock().settings().actions.command(event).map(str::to_owned);
        let command = command.ok_or_else(|| CommandError::new("noCommand", "no command for this event"))?;
        let display = session::watched(&app).filter(|info| info.address == address).and_then(|info| info.display);
        let context = context_of(&app, address, display);
        let point = (event == ActionEvent::Take).then_some(Point { x: 0.5, y: 0.5 });
        Ok(run_logged(event, &command, &actions::environment(event, ActionTrigger::Test, &context, point)))
    })
    .await
    .map_err(|error| CommandError::new("unknown", error))?
}

/// `None` or blank: the commands get the host's name.
#[tauri::command]
pub fn set_host_action_name(
    address: String,
    name: Option<String>,
    store: State<'_, Store>,
) -> Result<Vec<HostEntry>, CommandError> {
    let address = hosts::parse_address(&address).map_err(|error| CommandError::new("invalidAddress", error))?;
    let mut store = store.lock();
    store.set_action_name(address, name.as_deref());
    Ok(store.hosts())
}

/// The stream window just opened.
pub fn set_view(app: &AppHandle, view: &Arc<dyn StreamView>) {
    *lock(&app.state::<StreamActions>().view) = Some(Arc::downgrade(view));
}

/// The stream started: the commands will get its host, and its own command runs.
pub fn stream_started(app: &AppHandle, address: SocketAddr, display: Option<String>) {
    let actions = app.state::<StreamActions>();
    let context = context_of(app, address, display);
    *lock(&actions.context) = Some(context.clone());
    actions.has_taken.store(false, Ordering::Release);
    run_in_background(app, move |app| run_event(app, ActionEvent::Started, &context));
}

/// The stream ended: control goes back if it was taken, then the end's own command runs.
pub fn stream_ended(app: &AppHandle) {
    let actions = app.state::<StreamActions>();
    let Some(context) = lock(&actions.context).take() else {
        return;
    };
    let has_taken = actions.has_taken.swap(false, Ordering::AcqRel);
    run_in_background(app, move |app| {
        if has_taken {
            run_event(app, ActionEvent::Release, &context);
        }
        run_event(app, ActionEvent::Stopped, &context);
    });
}

/// Asked from the stream window; a failure shows there.
pub fn take_control(app: &AppHandle, trigger: ActionTrigger, point: Option<Point>) {
    let actions = app.state::<StreamActions>();
    let Some(context) = lock(&actions.context).clone() else {
        return;
    };
    let Some(command) = app.state::<Store>().lock().settings().actions.command(ActionEvent::Take).map(str::to_owned)
    else {
        return;
    };
    if !lock(&actions.gate).try_start(Instant::now()) {
        log::debug!("Take control ignored: the previous command is running or just ended");
        return;
    }
    actions.has_taken.store(true, Ordering::Release);
    run_in_background(app, move |app| {
        let environment = actions::environment(ActionEvent::Take, trigger, &context, point);
        let result = run_logged(ActionEvent::Take, &command, &environment);
        let actions = app.state::<StreamActions>();
        lock(&actions.gate).finished(Instant::now());
        show_failure(app, &result);
    });
}

/// Commands still running: the app does not quit yet.
pub fn is_busy(app: &AppHandle) -> bool {
    app.try_state::<StreamActions>().is_some_and(|actions| actions.running.load(Ordering::Acquire) > 0)
}

fn run_event(app: &AppHandle, event: ActionEvent, context: &ActionContext) {
    let command = app.state::<Store>().lock().settings().actions.command(event).map(str::to_owned);
    if let Some(command) = command {
        run_logged(event, &command, &actions::environment(event, ActionTrigger::Stream, context, None));
    }
}

fn run_logged(event: ActionEvent, command: &str, environment: &[(&'static str, String)]) -> ActionResult {
    log::info!("Running the {:?} command", event.name());
    log::debug!("Command: {command:?}");
    let result = actions::run(command, environment);
    if result.is_success() {
        log::info!("The {:?} command succeeded in {} ms", event.name(), result.millis);
    } else {
        log::warn!(
            "The {:?} command ended as {:?}, code {:?}, after {} ms: {:?}",
            event.name(),
            result.status,
            result.code,
            result.millis,
            result.message
        );
    }
    result
}

fn show_failure(app: &AppHandle, result: &ActionResult) {
    let texts = session::menu_texts(app);
    let view = lock(&app.state::<StreamActions>().view).as_ref().and_then(Weak::upgrade);
    if let (Some(notice), Some(view)) = (actions::failure_notice(&texts, result), view) {
        view.show_notice(&notice);
    }
}

fn run_in_background(app: &AppHandle, work: impl FnOnce(&AppHandle) + Send + 'static) {
    let app = app.clone();
    app.state::<StreamActions>().running.fetch_add(1, Ordering::AcqRel);
    thread::spawn(move || {
        work(&app);
        app.state::<StreamActions>().running.fetch_sub(1, Ordering::AcqRel);
        crate::quit_if_idle(&app);
    });
}

/// The host as the commands see it: its name in Miroar, and the one the user gave it for them.
fn context_of(app: &AppHandle, address: SocketAddr, display: Option<String>) -> ActionContext {
    let host = app.state::<Store>().lock().hosts().into_iter().find(|host| host.address == address);
    let host_name = host.as_ref().map_or_else(|| address.ip().to_string(), |host| host.name.clone());
    ActionContext {
        host_alias: host.as_ref().and_then(|host| host.action_name.clone()).unwrap_or_else(|| host_name.clone()),
        host_name,
        host_id: host.as_ref().and_then(|host| host.server_id.clone()),
        host_address: address.ip(),
        display: display.or_else(|| host.and_then(|host| host.display)),
    }
}
