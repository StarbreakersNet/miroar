//! Commands from other apps (Shortcuts, Keyboard Maestro, Raycast, scripts): `miroar watch …` talks
//! to the running app over 127.0.0.1, one JSON line each way. The port and a token are in `api.json`,
//! next to `client.json`, readable by its owner only: another user of the client cannot send commands.

use std::fs;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::platform::WindowMode;
use crate::store::write_private;

const MAX_LINE: u64 = 64 * 1024;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);
/// Watching can wait for the PIN typed on the host.
const REPLY_TIMEOUT: Duration = Duration::from_secs(180);

/// A tool waits for it to place the pointer.
const LOCATE_REPLY_TIMEOUT: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "command", rename_all = "camelCase")]
pub enum Request {
    Watch(WatchRequest),
    Locate(LocateRequest),
    Stop,
    Status,
    Hosts,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchRequest {
    /// A saved or announced host: its name, its address or its id.
    pub host: String,
    /// For this time only: the display's number in the app's list, its name or its id.
    pub display: Option<String>,
    /// For this time only.
    pub window: Option<WindowMode>,
}

/// Where a point of the watched host's display is on this client's displays.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocateRequest {
    /// The host's name, the one it has for the commands, its address or its id; `None`: the watched one.
    pub host: Option<String>,
    /// The host's display: its number in the app's list, its name or its id; `None`: the watched one.
    pub display: Option<String>,
    /// From 0 to 1, from the display's top left corner.
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "reply", rename_all = "camelCase")]
pub enum Reply {
    Done,
    /// The answer to [`Request::Locate`]; see [`ScreenPoint`](crate::platform::ScreenPoint).
    Point {
        x: f64,
        y: f64,
        display: String,
    },
    Status(Status),
    Hosts {
        hosts: Vec<HostLine>,
    },
    Failed {
        message: String,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub watching: Option<WatchedHost>,
    pub connecting: Option<SocketAddr>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchedHost {
    pub name: String,
    pub address: SocketAddr,
    pub display: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HostLine {
    pub name: String,
    pub address: SocketAddr,
    pub id: Option<String>,
    pub is_saved: bool,
    pub is_paired: bool,
    pub is_on_local_network: bool,
}

#[derive(Serialize, Deserialize)]
struct ApiFile {
    port: u16,
    token: String,
}

#[derive(Serialize, Deserialize)]
struct Envelope {
    token: String,
    request: Request,
}

#[derive(Debug)]
pub enum CallError {
    /// No app answers: not started, or `api.json` left by an app that stopped.
    NotRunning,
    Failed(String),
}

pub type Handler = Arc<dyn Fn(Request) -> Reply + Send + Sync>;

/// The running local API. A command can end the app (`stop` with no window left): the app waits
/// for its reply to be sent before quitting.
pub struct LocalApi {
    answering: Arc<AtomicUsize>,
}

impl LocalApi {
    /// Returns once every command has its reply, or after `timeout`.
    pub fn wait_replies(&self, timeout: Duration) {
        let deadline = Instant::now() + timeout;
        while self.answering.load(Ordering::Acquire) > 0 && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(20));
        }
    }
}

/// Counts a command from its reception until its reply is sent.
struct Answering(Arc<AtomicUsize>);

impl Answering {
    fn new(count: &Arc<AtomicUsize>) -> Self {
        count.fetch_add(1, Ordering::AcqRel);
        Self(count.clone())
    }
}

impl Drop for Answering {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

/// `~/Library/Application Support/Miroar/api.json` on macOS.
pub fn default_path() -> Option<PathBuf> {
    dirs::data_dir().map(|dir| dir.join("Miroar").join("api.json"))
}

/// Answers commands until the process ends; each connection has its own thread, since watching blocks.
pub fn serve(path: &Path, handler: Handler) -> io::Result<LocalApi> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let token = crate::store::hex(&miroar_protocol::crypto::random_bytes::<32>());
    let file = ApiFile { port: listener.local_addr()?.port(), token: token.clone() };
    write_private(path, serde_json::to_string(&file).map_err(io::Error::other)?.as_bytes())?;
    let token = Arc::new(token);
    let answering = Arc::new(AtomicUsize::new(0));
    let count = answering.clone();
    thread::Builder::new().name("local-api".into()).spawn(move || {
        for stream in listener.incoming().flatten() {
            let (token, handler, answering) = (token.clone(), handler.clone(), Answering::new(&count));
            let _ = thread::Builder::new().name("local-api-request".into()).spawn(move || {
                answer(stream, &token, handler.as_ref());
                drop(answering);
            });
        }
    })?;
    Ok(LocalApi { answering })
}

fn answer(mut stream: TcpStream, token: &str, handler: &(dyn Fn(Request) -> Reply + Send + Sync)) {
    let _ = stream.set_read_timeout(Some(REQUEST_TIMEOUT));
    let reply = match read_line(&stream).and_then(|line| parse_request(&line, token)) {
        Ok(request) => handler(request),
        Err(message) => {
            log::warn!("Local command refused: {message}");
            Reply::Failed { message }
        }
    };
    if let Ok(mut line) = serde_json::to_string(&reply) {
        line.push('\n');
        let _ = stream.write_all(line.as_bytes());
    }
}

fn parse_request(line: &str, token: &str) -> Result<Request, String> {
    let envelope: Envelope = serde_json::from_str(line).map_err(|error| format!("invalid request: {error}"))?;
    if !is_same_token(&envelope.token, token) {
        return Err("invalid token".to_owned());
    }
    Ok(envelope.request)
}

fn is_same_token(given: &str, expected: &str) -> bool {
    given.len() == expected.len() && given.bytes().zip(expected.bytes()).fold(0, |diff, (a, b)| diff | (a ^ b)) == 0
}

fn read_line(stream: &TcpStream) -> Result<String, String> {
    let mut line = String::new();
    BufReader::new(stream.take(MAX_LINE)).read_line(&mut line).map_err(|error| error.to_string())?;
    if line.ends_with('\n') { Ok(line) } else { Err("request too long or cut off".to_owned()) }
}

/// Sends a command to the running app and waits for its reply.
pub fn call(path: &Path, request: &Request) -> Result<Reply, CallError> {
    let file = fs::read_to_string(path).map_err(|_| CallError::NotRunning)?;
    let file: ApiFile = serde_json::from_str(&file).map_err(|_| CallError::NotRunning)?;
    let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, file.port)).map_err(|_| CallError::NotRunning)?;
    let failed = |error: io::Error| CallError::Failed(error.to_string());
    let timeout = if matches!(request, Request::Locate(_)) { LOCATE_REPLY_TIMEOUT } else { REPLY_TIMEOUT };
    stream.set_read_timeout(Some(timeout)).map_err(failed)?;
    let mut line = serde_json::to_string(&Envelope { token: file.token, request: request.clone() })
        .map_err(|error| CallError::Failed(error.to_string()))?;
    line.push('\n');
    stream.write_all(line.as_bytes()).map_err(failed)?;
    let reply = read_line(&stream).map_err(CallError::Failed)?;
    serde_json::from_str(&reply).map_err(|error| CallError::Failed(format!("invalid reply: {error}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("miroar-api-test-{}-{name}", std::process::id())).join("api.json")
    }

    #[test]
    fn a_command_reaches_the_handler() {
        let path = temp_path("call");
        let handler: Handler = Arc::new(|request| match request {
            Request::Watch(watch) => Reply::Failed { message: watch.host },
            _ => Reply::Done,
        });
        serve(&path, handler).unwrap();
        assert_eq!(call(&path, &Request::Stop).unwrap(), Reply::Done);
        let watch = Request::Watch(WatchRequest { host: "Tower".into(), ..WatchRequest::default() });
        assert_eq!(call(&path, &watch).unwrap(), Reply::Failed { message: "Tower".into() });
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn a_wrong_token_is_refused() {
        let path = temp_path("token");
        let handler: Handler = Arc::new(|_| Reply::Done);
        serve(&path, handler).unwrap();
        let file: ApiFile = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        let forged = ApiFile { port: file.port, token: "0".repeat(file.token.len()) };
        fs::write(&path, serde_json::to_string(&forged).unwrap()).unwrap();
        assert!(matches!(call(&path, &Request::Stop).unwrap(), Reply::Failed { .. }));
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn without_an_app_nothing_runs() {
        assert!(matches!(call(&temp_path("none"), &Request::Status), Err(CallError::NotRunning)));
    }

    #[cfg(unix)]
    #[test]
    fn only_its_owner_reads_the_token() {
        use std::os::unix::fs::PermissionsExt;
        let path = temp_path("private");
        serve(&path, Arc::new(|_| Reply::Done)).unwrap();
        assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn requests_keep_their_shape() {
        let request = Request::Watch(WatchRequest {
            host: "Tower".into(),
            display: Some("2".into()),
            window: Some(WindowMode::Borderless),
        });
        let text = serde_json::to_string(&request).unwrap();
        assert_eq!(text, r#"{"command":"watch","host":"Tower","display":"2","window":"borderless"}"#);
        assert_eq!(serde_json::from_str::<Request>(&text).unwrap(), request);
    }
}
