//! Command line, for other apps (Shortcuts, Keyboard Maestro, Raycast, scripts). `watch`, `locate`,
//! `stop`, `status` and `hosts` go to the running app through `local_api`; `watch` starts the app first if
//! needed. Exit code 0 on success, 1 otherwise, with the reason on the error output.

use std::ffi::OsString;
use std::io::{self, Write};
use std::net::SocketAddr;
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use miroar_client_core::local_api::{self, CallError, HostLine, LocateRequest, Reply, Request, Status, WatchRequest};
use miroar_client_core::platform::WindowMode;
use miroar_client_core::store::ClientStore;

use crate::host::HIDDEN_ARG;
use crate::host::boot::{self, AGENT_ARG, INSTALL_ARG, PREPARE_UNINSTALL_ARG, REMOVE_ARG, SERVICE_ARG, UNINSTALL_ARG};
use crate::mode::AppMode;

/// Passed by the client to its new version after an update with its host: it watches that host
/// again as soon as the host is back. With `--display` and `--window`, like `watch`.
pub const RESUME_ARG: &str = "--resume";

const START_TIMEOUT: Duration = Duration::from_secs(20);
const START_POLL: Duration = Duration::from_millis(250);

const HELP: &str = "\
Usage: miroar [--hidden]
       miroar watch HOST [--display DISPLAY] [--window MODE]
       miroar locate HOST --at X,Y [--display DISPLAY]
       miroar stop
       miroar status
       miroar hosts

  watch HOST         watch a host: its name, its address or its id (see `miroar hosts`).
                     Starts Miroar if needed, and waits until the stream is shown
  --display DISPLAY  host display to watch, this time only: its number in the app's list,
                     its name or its id
  --window MODE      stream window, this time only: windowed, borderless or fullscreen
  locate HOST        where a point of the watched host's display is on this client's screen, for
                     a tool that places the cursor there. Prints one line, \"X,Y DISPLAY\": the
                     position on the client's display, from 0 to 1 from its top left corner,
                     then this display's number. Fails when that point is not visible
  --at X,Y           the point on the host's display, from 0 to 1 from its top left corner
                     An empty HOST or DISPLAY means the watched one
  stop               stop watching
  status             what is watched, one item per line
  hosts              saved hosts and those announced on the local network, one per line:
                     name, address, paired|unpaired|unsaved, announced|-
  --hidden           start without showing the main window
  --help, --version
";

#[derive(Debug, PartialEq)]
pub enum Start {
    App {
        is_hidden: bool,
        /// The host to watch again, an address: see [`RESUME_ARG`].
        resume: Option<WatchRequest>,
    },
    /// Started by Windows, the UAC prompt or the uninstaller (see `host::boot`).
    Host(boot::Command),
    Exit(i32),
}

#[derive(Debug, PartialEq)]
enum Parsed {
    App { is_hidden: bool, resume: Option<WatchRequest> },
    Command(Request),
    Host(boot::Command),
    Help,
    Version,
}

/// Runs a command and says to exit, or says how to start the app.
pub fn start(mode: AppMode) -> Start {
    match parse(std::env::args().skip(1)) {
        Ok(Parsed::App { is_hidden, resume }) => Start::App { is_hidden, resume },
        Ok(Parsed::Help) => Start::Exit(print(&format!("Miroar {}\n\n{HELP}", env!("CARGO_PKG_VERSION")))),
        Ok(Parsed::Version) => Start::Exit(print(&format!("miroar {}\n", env!("CARGO_PKG_VERSION")))),
        Ok(Parsed::Command(_)) if mode == AppMode::Host => {
            Start::Exit(fail("commands are for the client app; this one runs the host"))
        }
        Ok(Parsed::Command(request)) => Start::Exit(run(&request)),
        Ok(Parsed::Host(command)) if mode == AppMode::Host => Start::Host(command),
        Ok(Parsed::Host(_)) => Start::Exit(fail("the start with Windows is for the host app")),
        Err(message) => Start::Exit(fail(&format!("{message} (see miroar --help)"))),
    }
}

fn parse(args: impl IntoIterator<Item = String>) -> Result<Parsed, String> {
    let mut args = args.into_iter();
    let mut command = None;
    let mut watch = WatchRequest::default();
    let (mut is_hidden, mut has_watch_options) = (false, false);
    let mut resume = None;
    let mut unknown = None;
    let (mut locate_host, mut at) = (String::new(), None);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "watch" => {
                watch.host = args.next().ok_or("watch needs a host: its name, its address or its id")?;
                command = Some(Request::Watch(WatchRequest::default()));
            }
            "locate" => {
                locate_host = args.next().ok_or("locate needs a host: its name, its address or its id")?;
                command = Some(Request::Locate(LocateRequest { host: None, display: None, x: 0.0, y: 0.0 }));
            }
            "--at" => at = Some(parse_position(&args.next().unwrap_or_default())?),
            "stop" => command = Some(Request::Stop),
            "status" => command = Some(Request::Status),
            "hosts" => command = Some(Request::Hosts),
            "--display" => {
                watch.display = Some(args.next().ok_or("--display needs a display")?);
                has_watch_options = true;
            }
            "--window" => {
                watch.window = Some(parse_window(&args.next().unwrap_or_default())?);
                has_watch_options = true;
            }
            HIDDEN_ARG => is_hidden = true,
            RESUME_ARG => resume = Some(args.next().ok_or("--resume needs a host address")?),
            SERVICE_ARG => return Ok(Parsed::Host(boot::Command::Service)),
            AGENT_ARG => return Ok(Parsed::Host(boot::Command::Agent)),
            PREPARE_UNINSTALL_ARG => return Ok(Parsed::Host(boot::Command::PrepareUninstall)),
            INSTALL_ARG | UNINSTALL_ARG | REMOVE_ARG => {
                let staging = args.next().ok_or_else(|| format!("{arg} needs a folder"))?.into();
                return Ok(Parsed::Host(match arg.as_str() {
                    INSTALL_ARG => boot::Command::Install(staging),
                    UNINSTALL_ARG => boot::Command::Uninstall(staging),
                    _ => boot::Command::Remove(staging),
                }));
            }
            "--help" | "-h" => return Ok(Parsed::Help),
            "--version" | "-V" => return Ok(Parsed::Version),
            // Added by macOS to apps opened from the Finder.
            arg if arg.starts_with("-psn_") => {}
            _ => unknown = unknown.or(Some(arg)),
        }
    }
    // Without a command, the app starts whatever the system or an older version passes.
    if let (Some(_), Some(arg)) = (&command, unknown) {
        return Err(format!("unknown argument {arg:?}"));
    }
    match command {
        Some(Request::Locate(_)) if watch.window.is_some() => Err("--window goes with watch".to_owned()),
        Some(Request::Locate(_)) => {
            let (x, y) = at.ok_or("locate needs --at X,Y")?;
            let host = given(locate_host);
            Ok(Parsed::Command(Request::Locate(LocateRequest { host, display: watch.display.and_then(given), x, y })))
        }
        _ if at.is_some() => Err("--at goes with locate".to_owned()),
        Some(Request::Watch(_)) => Ok(Parsed::Command(Request::Watch(watch))),
        None if resume.is_some() => {
            let resume = resume.map(|host| WatchRequest { host, ..watch });
            Ok(Parsed::App { is_hidden, resume })
        }
        _ if has_watch_options => Err("--display and --window do not go with this command".to_owned()),
        Some(request) => Ok(Parsed::Command(request)),
        None => Ok(Parsed::App { is_hidden, resume: None }),
    }
}

/// The arguments that make the next version resume watching, after the update.
pub fn resume_args(address: SocketAddr, display: Option<&str>, window: Option<WindowMode>) -> Vec<OsString> {
    let mut args: Vec<OsString> = vec![RESUME_ARG.into(), address.to_string().into()];
    if let Some(display) = display {
        args.extend(["--display".into(), display.into()]);
    }
    if let Some(window) = window {
        args.extend(["--window".into(), window_name(window).into()]);
    }
    args
}

fn given(text: String) -> Option<String> {
    Some(text).filter(|text| !text.trim().is_empty())
}

fn parse_position(text: &str) -> Result<(f64, f64), String> {
    let number = |text: &str| text.trim().parse::<f64>().ok().filter(|value| (0.0..=1.0).contains(value));
    text.split_once(',')
        .and_then(|(x, y)| Some((number(x)?, number(y)?)))
        .ok_or_else(|| "--at needs X,Y, two numbers from 0 to 1".to_owned())
}

fn window_name(mode: WindowMode) -> &'static str {
    match mode {
        WindowMode::Windowed => "windowed",
        WindowMode::Borderless => "borderless",
        WindowMode::Fullscreen => "fullscreen",
    }
}

fn parse_window(text: &str) -> Result<WindowMode, String> {
    match text {
        "windowed" => Ok(WindowMode::Windowed),
        "borderless" => Ok(WindowMode::Borderless),
        "fullscreen" => Ok(WindowMode::Fullscreen),
        _ => Err("--window needs windowed, borderless or fullscreen".to_owned()),
    }
}

fn run(request: &Request) -> i32 {
    let Some(path) = local_api::default_path() else {
        return fail("no data folder for this user");
    };
    let reply = match (local_api::call(&path, request), request) {
        (Err(CallError::NotRunning), Request::Watch(_)) => start_app().and_then(|()| call_when_started(&path, request)),
        (Err(CallError::NotRunning), Request::Locate(_)) => Err("Miroar is not running".to_owned()),
        (Err(CallError::NotRunning), Request::Stop) => Ok(Reply::Done),
        (Err(CallError::NotRunning), Request::Status) => return print("running: no\nwatching: no\n"),
        (Err(CallError::NotRunning), Request::Hosts) => Ok(Reply::Hosts { hosts: saved_hosts() }),
        (Err(CallError::Failed(message)), _) => Err(message),
        (Ok(reply), _) => Ok(reply),
    };
    match reply {
        Ok(Reply::Done) => 0,
        Ok(Reply::Point { x, y, display }) => print(&point_text(x, y, &display)),
        Ok(Reply::Status(status)) => print(&status_text(&status)),
        Ok(Reply::Hosts { hosts }) => print(&hosts_text(&hosts)),
        Ok(Reply::Failed { message }) | Err(message) => fail(&message),
    }
}

/// Opened through `open` on macOS: an app started by another one would have its Local Network
/// permission asked for, and refused, in that other app's name.
fn start_app() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|error| format!("cannot find Miroar: {error}"))?;
    let bundle = exe.ancestors().nth(3).filter(|dir| dir.extension().is_some_and(|ext| ext == "app"));
    let mut command = match bundle {
        Some(bundle) if cfg!(target_os = "macos") => {
            let mut command = Command::new("open");
            command.arg("-a").arg(bundle).arg("--args");
            command
        }
        _ => Command::new(&exe),
    };
    command.arg(HIDDEN_ARG).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    command.spawn().map(drop).map_err(|error| format!("cannot start Miroar: {error}"))
}

fn call_when_started(path: &Path, request: &Request) -> Result<Reply, String> {
    let deadline = Instant::now() + START_TIMEOUT;
    loop {
        match local_api::call(path, request) {
            Ok(reply) => return Ok(reply),
            Err(CallError::Failed(message)) => return Err(message),
            Err(CallError::NotRunning) if Instant::now() > deadline => return Err("Miroar did not start".to_owned()),
            Err(CallError::NotRunning) => thread::sleep(START_POLL),
        }
    }
}

/// Without the app: no announced host, and the file is only read if it exists.
fn saved_hosts() -> Vec<HostLine> {
    let Some(path) = ClientStore::default_path().filter(|path| path.exists()) else {
        return Vec::new();
    };
    ClientStore::open(Some(path))
        .hosts()
        .into_iter()
        .map(|host| HostLine {
            name: host.name,
            address: host.address,
            id: host.server_id,
            is_saved: true,
            is_paired: host.is_paired,
            is_on_local_network: false,
        })
        .collect()
}

/// Six decimals: less than a pixel on any display.
fn point_text(x: f64, y: f64, display: &str) -> String {
    format!("{x:.6},{y:.6} {display}\n")
}

fn status_text(status: &Status) -> String {
    let watching = status.watching.as_ref();
    let connecting = status.connecting.map(|address| address.to_string()).unwrap_or_default();
    format!(
        "running: yes\nwatching: {}\nhost: {}\naddress: {}\ndisplay: {}\nconnecting: {connecting}\n",
        if watching.is_some() { "yes" } else { "no" },
        watching.map(|host| host.name.as_str()).unwrap_or_default(),
        watching.map(|host| host.address.to_string()).unwrap_or_default(),
        watching.and_then(|host| host.display.as_deref()).unwrap_or_default(),
    )
}

fn hosts_text(hosts: &[HostLine]) -> String {
    hosts
        .iter()
        .map(|host| {
            let state = match (host.is_saved, host.is_paired) {
                (false, _) => "unsaved",
                (true, true) => "paired",
                (true, false) => "unpaired",
            };
            let heard = if host.is_on_local_network { "announced" } else { "-" };
            format!("{}\t{}\t{state}\t{heard}\n", host.name, host.address)
        })
        .collect()
}

fn print(text: &str) -> i32 {
    let _ = io::stdout().write_all(text.as_bytes());
    0
}

fn fail(message: &str) -> i32 {
    let _ = writeln!(io::stderr(), "miroar: {message}");
    1
}

#[cfg(test)]
mod tests {
    use super::*;
    use miroar_client_core::local_api::WatchedHost;

    fn parse_line(line: &str) -> Result<Parsed, String> {
        parse(line.split_whitespace().map(str::to_owned))
    }

    #[test]
    fn without_a_command_the_app_starts() {
        assert_eq!(parse_line(""), Ok(Parsed::App { is_hidden: false, resume: None }));
        assert_eq!(parse_line("--hidden -psn_0_12345"), Ok(Parsed::App { is_hidden: true, resume: None }));
    }

    #[test]
    fn the_new_version_resumes_what_the_old_one_watched() {
        let address = "192.168.1.20:47300".parse().unwrap();
        let args = resume_args(address, Some("\\\\.\\DISPLAY2"), Some(WindowMode::Fullscreen));
        let mut line: Vec<String> = args.into_iter().map(|arg| arg.into_string().unwrap()).collect();
        line.push(HIDDEN_ARG.into());
        let resume = WatchRequest {
            host: "192.168.1.20:47300".into(),
            display: Some("\\\\.\\DISPLAY2".into()),
            window: Some(WindowMode::Fullscreen),
        };
        assert_eq!(parse(line), Ok(Parsed::App { is_hidden: true, resume: Some(resume) }));
        assert!(parse_line("--resume").is_err());
    }

    #[test]
    fn windows_starts_the_host_service() {
        assert_eq!(parse_line("--service"), Ok(Parsed::Host(boot::Command::Service)));
        assert_eq!(parse_line("--agent"), Ok(Parsed::Host(boot::Command::Agent)));
        assert_eq!(
            parse_line(r"--install-service C:\Temp\miroar-boot-1"),
            Ok(Parsed::Host(boot::Command::Install(r"C:\Temp\miroar-boot-1".into())))
        );
        assert!(parse_line("--uninstall-service").is_err());
        assert_eq!(parse_line("--prepare-uninstall"), Ok(Parsed::Host(boot::Command::PrepareUninstall)));
    }

    #[test]
    fn watch_takes_its_options_in_any_order() {
        let expected = Parsed::Command(Request::Watch(WatchRequest {
            host: "Tower".into(),
            display: Some("2".into()),
            window: Some(WindowMode::Borderless),
        }));
        assert_eq!(parse_line("watch Tower --display 2 --window borderless"), Ok(expected));
        let expected = Parsed::Command(Request::Watch(WatchRequest {
            host: "Tower".into(),
            display: None,
            window: Some(WindowMode::Fullscreen),
        }));
        assert_eq!(parse_line("--window fullscreen watch Tower"), Ok(expected));
    }

    #[test]
    fn locate_takes_a_point_of_the_host() {
        let args = |line: &[&str]| parse(line.iter().map(|&arg| arg.to_owned()));
        let locate = |host: Option<&str>, display: Option<&str>| {
            let (host, display) = (host.map(str::to_owned), display.map(str::to_owned));
            Ok(Parsed::Command(Request::Locate(LocateRequest { host, display, x: 0.25, y: 0.6 })))
        };
        let given = args(&["locate", "Gaming host", "--at", "0.25,0.6", "--display", r"\\?\DISPLAY#1"]);
        assert_eq!(given, locate(Some("Gaming host"), Some(r"\\?\DISPLAY#1")));
        assert_eq!(args(&["locate", "", "--display", "", "--at", "0.25,0.6"]), locate(None, None));
        for position in ["", ",", "0.5", "0.5,1.2", "NaN,0", "a,b"] {
            assert!(args(&["locate", "Tower", "--at", position]).is_err(), "{position:?}");
        }
        assert!(parse_line("locate Tower").is_err());
        assert!(parse_line("locate Tower --at 0,0 --window fullscreen").is_err());
        assert!(parse_line("watch Tower --at 0,0").is_err());
    }

    #[test]
    fn a_point_is_one_line_with_its_display() {
        assert_eq!(point_text(0.25, 2.0 / 3.0, "1"), "0.250000,0.666667 1\n");
    }

    #[test]
    fn mistakes_are_explained() {
        assert!(parse_line("watch").is_err());
        assert!(parse_line("watch Tower --window huge").is_err());
        assert!(parse_line("stop --display 2").is_err());
        assert!(parse_line("watch Tower --fast").is_err());
        assert_eq!(parse_line("--updated"), Ok(Parsed::App { is_hidden: false, resume: None }));
        assert_eq!(parse_line("status"), Ok(Parsed::Command(Request::Status)));
    }

    #[test]
    fn status_is_easy_to_parse() {
        let status = Status {
            watching: Some(WatchedHost {
                name: "Tower".into(),
                address: "192.168.1.20:47300".parse().unwrap(),
                display: Some("Odyssey Ark".into()),
            }),
            connecting: None,
        };
        assert_eq!(
            status_text(&status),
            "running: yes\nwatching: yes\nhost: Tower\naddress: 192.168.1.20:47300\ndisplay: Odyssey Ark\nconnecting: \n"
        );
    }

    #[test]
    fn hosts_are_one_per_line() {
        let host = |name: &str, is_saved, is_paired, is_on_local_network| HostLine {
            name: name.into(),
            address: "192.168.1.20:47300".parse().unwrap(),
            id: None,
            is_saved,
            is_paired,
            is_on_local_network,
        };
        let hosts = [host("Tower", true, true, true), host("Lounge", false, false, true)];
        assert_eq!(
            hosts_text(&hosts),
            "Tower\t192.168.1.20:47300\tpaired\tannounced\nLounge\t192.168.1.20:47300\tunsaved\tannounced\n"
        );
    }
}
