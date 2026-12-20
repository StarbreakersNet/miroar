//! Commands the user sets to run on stream events: taking control of the watched host with a
//! keyboard and mouse sharing tool (Baskul…), or anything a shell can do. Miroar stays view-only:
//! it only runs the command.
//!
//! A command learns about the stream only through environment variables: a host's name comes from
//! the host, and pasting it into the command line would let a host run code on this client. The
//! commands live only in this client's settings: neither a host nor the local API can set them.

use std::io::Read;
use std::net::IpAddr;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::platform::MenuTexts;

/// A command still running after this is stopped.
pub const TIMEOUT: Duration = Duration::from_secs(5);
/// After a "take control" command ends, the next one waits this long: a burst of clicks runs it once.
pub const COOLDOWN: Duration = Duration::from_secs(1);
const POLL_INTERVAL: Duration = Duration::from_millis(20);
/// A process that kept the command's output open (started in the background) is not waited for longer.
const OUTPUT_WAIT: Duration = Duration::from_millis(300);
const OUTPUT_LIMIT: usize = 4096;
const MESSAGE_LIMIT: usize = 200;
/// A click that moves further than this, in points, is a drag.
pub const CLICK_SLOP: f64 = 4.0;
/// A press longer than this is not a click.
pub const CLICK_MAX_S: f64 = 0.5;

/// Which click on the stream's picture takes control. The bar's button and the shortcut always do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TakeTrigger {
    #[default]
    Click,
    DoubleClick,
    OptionClick,
    /// Only the bar's button and the shortcut.
    Off,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ActionSettings {
    pub take_trigger: TakeTrigger,
    pub take: String,
    /// Run when the stream ends after control was taken during it.
    pub release: String,
    pub started: String,
    pub stopped: String,
}

impl ActionSettings {
    /// `None` when the user left it empty.
    pub fn command(&self, event: ActionEvent) -> Option<&str> {
        let command = match event {
            ActionEvent::Take => &self.take,
            ActionEvent::Release => &self.release,
            ActionEvent::Started => &self.started,
            ActionEvent::Stopped => &self.stopped,
        };
        Some(command.trim()).filter(|command| !command.is_empty())
    }

    /// The stream window offers to take control: `None` without a command for it.
    pub fn take_trigger(&self) -> Option<TakeTrigger> {
        self.command(ActionEvent::Take).map(|_| self.take_trigger)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ActionEvent {
    Take,
    Release,
    Started,
    Stopped,
}

impl ActionEvent {
    pub fn name(self) -> &'static str {
        match self {
            Self::Take => "take",
            Self::Release => "release",
            Self::Started => "started",
            Self::Stopped => "stopped",
        }
    }
}

/// What made the command run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionTrigger {
    Click,
    /// The bar's button or the "…" menu's item.
    Button,
    Shortcut,
    /// The stream started or ended.
    Stream,
    /// The settings' "Test" button.
    Test,
}

impl ActionTrigger {
    pub fn name(self) -> &'static str {
        match self {
            Self::Click => "click",
            Self::Button => "button",
            Self::Shortcut => "shortcut",
            Self::Stream => "stream",
            Self::Test => "test",
        }
    }
}

/// A point of the host's picture, from 0 to 1, from its top left corner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

/// The modifier keys held during a click.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Modifiers {
    pub command: bool,
    pub control: bool,
    pub option: bool,
    pub shift: bool,
}

/// Whether a click on the picture, the `count`-th in a row, takes control.
pub fn is_take_click(trigger: TakeTrigger, count: isize, modifiers: Modifiers) -> bool {
    let has_other = modifiers.command || modifiers.control || modifiers.shift;
    match trigger {
        TakeTrigger::Click => count == 1 && !has_other && !modifiers.option,
        TakeTrigger::DoubleClick => count == 2 && !has_other && !modifiers.option,
        TakeTrigger::OptionClick => count == 1 && !has_other && modifiers.option,
        TakeTrigger::Off => false,
    }
}

/// The watched host, as the commands see it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionContext {
    pub host_name: String,
    /// The name the user gave the host for the commands, its name otherwise.
    pub host_alias: String,
    pub host_id: Option<String>,
    pub host_address: IpAddr,
    /// The host display watched.
    pub display: Option<String>,
}

/// The variables given to a command.
pub fn environment(
    event: ActionEvent,
    trigger: ActionTrigger,
    context: &ActionContext,
    point: Option<Point>,
) -> Vec<(&'static str, String)> {
    let fraction = |value: f64| format!("{:.4}", value.clamp(0.0, 1.0));
    vec![
        ("MIROAR_EVENT", event.name().to_owned()),
        ("MIROAR_TRIGGER", trigger.name().to_owned()),
        ("MIROAR_HOST_NAME", context.host_name.clone()),
        ("MIROAR_HOST_ALIAS", context.host_alias.clone()),
        ("MIROAR_HOST_ID", context.host_id.clone().unwrap_or_default()),
        ("MIROAR_HOST_ADDRESS", context.host_address.to_string()),
        ("MIROAR_DISPLAY", context.display.clone().unwrap_or_default()),
        ("MIROAR_X", point.map(|point| fraction(point.x)).unwrap_or_default()),
        ("MIROAR_Y", point.map(|point| fraction(point.y)).unwrap_or_default()),
    ]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ActionStatus {
    Succeeded,
    /// Ended with another code than 0.
    Failed,
    TimedOut,
    /// The shell could not start.
    NotStarted,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActionResult {
    pub status: ActionStatus,
    pub code: Option<i32>,
    pub millis: u64,
    /// The first line the command wrote, its errors first; the reason it did not start otherwise.
    pub message: String,
}

impl ActionResult {
    pub fn is_success(&self) -> bool {
        self.status == ActionStatus::Succeeded
    }
}

/// The stream window's words for a command that did not succeed.
pub fn failure_notice(texts: &MenuTexts, result: &ActionResult) -> Option<String> {
    let title = match result.status {
        ActionStatus::Succeeded => return None,
        ActionStatus::Failed => {
            texts.action_failed.replace("{code}", &result.code.map_or_else(|| "?".to_owned(), |code| code.to_string()))
        }
        ActionStatus::TimedOut => texts.action_timed_out.clone(),
        ActionStatus::NotStarted => texts.action_not_started.clone(),
    };
    Some(if result.message.is_empty() || result.status == ActionStatus::NotStarted {
        title
    } else {
        format!("{title} · {}", result.message)
    })
}

/// One "take control" command at a time, then a pause.
#[derive(Debug, Default)]
pub struct TakeGate {
    is_running: bool,
    ready_at: Option<Instant>,
}

impl TakeGate {
    /// Whether a command may start now; it then counts as running until [`Self::finished`].
    pub fn try_start(&mut self, now: Instant) -> bool {
        let is_ready = !self.is_running && self.ready_at.is_none_or(|ready_at| now >= ready_at);
        if is_ready {
            self.is_running = true;
        }
        is_ready
    }

    pub fn finished(&mut self, now: Instant) {
        self.is_running = false;
        self.ready_at = Some(now + COOLDOWN);
    }
}

/// Runs `command` with the user's shell, waits for it at most [`TIMEOUT`]. Blocks: never on the
/// main thread.
pub fn run(command: &str, environment: &[(&'static str, String)]) -> ActionResult {
    run_within(command, environment, TIMEOUT)
}

fn run_within(command: &str, environment: &[(&'static str, String)], timeout: Duration) -> ActionResult {
    let start = Instant::now();
    let mut shell = shell_command(command);
    shell
        .envs(environment.iter().map(|(name, value)| (name, value.replace('\0', ""))))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = match shell.spawn() {
        Ok(child) => child,
        Err(error) => {
            log::warn!("Cannot start the shell for a command: {error}");
            return ActionResult {
                status: ActionStatus::NotStarted,
                code: None,
                millis: 0,
                message: error.to_string(),
            };
        }
    };
    let stdout = read_later(child.stdout.take());
    let stderr = read_later(child.stderr.take());
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if start.elapsed() < timeout => thread::sleep(POLL_INTERVAL),
            Ok(None) | Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
        }
    };
    let millis = u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX);
    let output = [stderr, stdout].map(|output| output.recv_timeout(OUTPUT_WAIT).unwrap_or_default());
    let message = first_line(&output[0]).or_else(|| first_line(&output[1])).unwrap_or_default();
    match status {
        Some(status) => {
            let code = status.code();
            let status = if status.success() { ActionStatus::Succeeded } else { ActionStatus::Failed };
            ActionResult { status, code, millis, message }
        }
        None => ActionResult { status: ActionStatus::TimedOut, code: None, millis, message },
    }
}

/// Through the user's login shell, which sets the same `PATH` as their terminal: an app started
/// from the Finder only has the system's.
#[cfg(not(windows))]
fn shell_command(command: &str) -> Command {
    let shell = std::env::var_os("SHELL")
        .map(std::path::PathBuf::from)
        .filter(|shell| shell.is_absolute() && shell.exists())
        .unwrap_or_else(|| {
            let zsh = std::path::PathBuf::from("/bin/zsh");
            if zsh.exists() { zsh } else { "/bin/sh".into() }
        });
    let mut shell = Command::new(shell);
    shell.arg("-l").arg("-c").arg(command);
    shell
}

/// `cmd` reads its command line as written: quoting it as an argument would change it.
#[cfg(windows)]
fn shell_command(command: &str) -> Command {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut shell = Command::new("cmd");
    shell.arg("/D").arg("/C").raw_arg(command).creation_flags(CREATE_NO_WINDOW);
    shell
}

/// The start of what `source` writes, once it ends.
fn read_later(source: Option<impl Read + Send + 'static>) -> mpsc::Receiver<String> {
    let (sender, receiver) = mpsc::channel();
    if let Some(source) = source {
        thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = source.take(OUTPUT_LIMIT as u64).read_to_end(&mut bytes);
            let _ = sender.send(String::from_utf8_lossy(&bytes).into_owned());
        });
    }
    receiver
}

fn first_line(text: &str) -> Option<String> {
    let line = text.lines().map(str::trim).find(|line| !line.is_empty())?;
    Some(line.chars().take(MESSAGE_LIMIT).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn context() -> ActionContext {
        ActionContext {
            host_name: "Gaming host".into(),
            host_alias: "Atelier".into(),
            host_id: Some("abc".into()),
            host_address: "192.168.1.20".parse().unwrap(),
            display: Some(r"\\.\DISPLAY2".into()),
        }
    }

    fn value<'a>(variables: &'a [(&'static str, String)], name: &str) -> &'a str {
        &variables.iter().find(|(key, _)| *key == name).expect("variable given").1
    }

    #[test]
    fn empty_commands_do_not_run_and_hide_the_take_control() {
        let mut settings = ActionSettings { take: "  ".into(), ..ActionSettings::default() };
        assert_eq!(settings.command(ActionEvent::Take), None);
        assert_eq!(settings.take_trigger(), None);
        settings.take = " baskul switch here ".into();
        settings.take_trigger = TakeTrigger::DoubleClick;
        assert_eq!(settings.command(ActionEvent::Take), Some("baskul switch here"));
        assert_eq!(settings.take_trigger(), Some(TakeTrigger::DoubleClick));
    }

    #[test]
    fn settings_without_actions_get_the_defaults() {
        let settings: ActionSettings = serde_json::from_str(r#"{"take":"x"}"#).unwrap();
        assert_eq!(settings.take_trigger, TakeTrigger::Click);
        assert_eq!(settings.release, "");
    }

    #[test]
    fn only_the_chosen_click_takes_control() {
        let none = Modifiers::default();
        let option = Modifiers { option: true, ..none };
        let command = Modifiers { command: true, ..none };
        assert!(is_take_click(TakeTrigger::Click, 1, none));
        assert!(!is_take_click(TakeTrigger::Click, 2, none));
        assert!(!is_take_click(TakeTrigger::Click, 1, command));
        assert!(!is_take_click(TakeTrigger::Click, 1, option));
        assert!(is_take_click(TakeTrigger::DoubleClick, 2, none));
        assert!(!is_take_click(TakeTrigger::DoubleClick, 1, none));
        assert!(is_take_click(TakeTrigger::OptionClick, 1, option));
        assert!(!is_take_click(TakeTrigger::OptionClick, 1, Modifiers { command: true, ..option }));
        assert!(!is_take_click(TakeTrigger::Off, 1, none));
    }

    #[test]
    fn the_command_gets_the_host_and_the_point_as_variables() {
        let variables =
            environment(ActionEvent::Take, ActionTrigger::Click, &context(), Some(Point { x: 0.5, y: 1.2 }));
        assert_eq!(value(&variables, "MIROAR_EVENT"), "take");
        assert_eq!(value(&variables, "MIROAR_TRIGGER"), "click");
        assert_eq!(value(&variables, "MIROAR_HOST_ALIAS"), "Atelier");
        assert_eq!(value(&variables, "MIROAR_HOST_ADDRESS"), "192.168.1.20");
        assert_eq!(value(&variables, "MIROAR_DISPLAY"), r"\\.\DISPLAY2");
        assert_eq!((value(&variables, "MIROAR_X"), value(&variables, "MIROAR_Y")), ("0.5000", "1.0000"));
        let released = environment(ActionEvent::Release, ActionTrigger::Stream, &context(), None);
        assert_eq!(value(&released, "MIROAR_X"), "");
    }

    #[test]
    fn a_burst_of_takes_runs_once_then_waits() {
        let mut gate = TakeGate::default();
        let now = Instant::now();
        assert!(gate.try_start(now));
        assert!(!gate.try_start(now));
        gate.finished(now);
        assert!(!gate.try_start(now + COOLDOWN / 2));
        assert!(gate.try_start(now + COOLDOWN));
    }

    #[test]
    fn a_failure_shows_its_code_and_first_line() {
        let texts = MenuTexts::default();
        let failed =
            ActionResult { status: ActionStatus::Failed, code: Some(1), millis: 3, message: "not connected".into() };
        assert_eq!(failure_notice(&texts, &failed).as_deref(), Some("The command failed (code 1) · not connected"));
        let done = ActionResult { status: ActionStatus::Succeeded, code: Some(0), millis: 3, message: String::new() };
        assert_eq!(failure_notice(&texts, &done), None);
    }

    #[cfg(unix)]
    #[test]
    fn values_reach_the_command_as_variables_never_as_code() {
        let mut hostile = context();
        hostile.host_name = "$(echo injected); echo injected".into();
        let variables = environment(ActionEvent::Take, ActionTrigger::Test, &hostile, None);
        let result = run(r#"printf '%s' "$MIROAR_HOST_NAME" >&2; exit 3"#, &variables);
        assert_eq!((result.status, result.code), (ActionStatus::Failed, Some(3)));
        assert_eq!(result.message, "$(echo injected); echo injected");
    }

    #[cfg(unix)]
    #[test]
    fn a_command_that_hangs_is_stopped() {
        let result = run_within("sleep 30", &[], Duration::from_millis(300));
        assert_eq!(result.status, ActionStatus::TimedOut);
        assert!(result.millis < 5_000);
    }
}
