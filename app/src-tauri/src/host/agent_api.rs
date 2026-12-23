//! Between the window and the host started with Windows (the agent, see `agent`): one JSON line
//! each way over 127.0.0.1, like `miroar watch` in client mode. The port and a token are in
//! `%ProgramData%\Miroar\agent.json`, which only the system, administrators and users signed in on
//! the screen can read. A `subscribe` connection stays open: the agent writes the host's events on
//! it, one line each, until the window or the agent goes away.

use std::fs;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use miroar_client_core::protocol::control::HostStats;
use miroar_client_core::protocol::crypto;
use miroar_client_core::protocol::logs::{LogPage, LogQuery};
use miroar_server::config::ServerConfig;
use miroar_server::store::hex;
use miroar_update::Channel;
use serde::{Deserialize, Serialize};
use serde_json::Value;

const MAX_LINE: u64 = 1024 * 1024;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);
/// The check encodes a few seconds of video.
const REPLY_TIMEOUT: Duration = Duration::from_secs(60);
const EVENT_TIMEOUT: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "request", rename_all = "camelCase")]
pub enum Request {
    Hello,
    Status,
    Pin,
    Settings,
    ApplySettings { settings: ServerConfig },
    RetryListening,
    ForgetClient { id: String },
    Check,
    UpdateInfo,
    UpdateCheck,
    UpdateInstall,
    UpdateSetChannel { channel: Channel },
    UpdateGoBack,
    ReadLogs { query: LogQuery },
    Subscribe,
}

/// Status, check report and update state go to the front end as they are: `Value`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "reply", rename_all = "camelCase")]
pub enum Reply {
    Hello {
        version: String,
        /// Read by the windows of 0.10.5 and earlier, still open when the agent updates itself.
        exe: PathBuf,
    },
    Value {
        value: Value,
    },
    Pin {
        pin: Option<String>,
    },
    Settings {
        settings: ServerConfig,
    },
    Logs {
        page: LogPage,
    },
    Done,
    /// `kind`: an error code of the front end (`hostBusy`, `saveFailed`…).
    Failed {
        kind: String,
        message: String,
    },
}

impl Reply {
    pub fn failed(kind: &str, message: impl ToString) -> Self {
        Self::Failed { kind: kind.to_owned(), message: message.to_string() }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "camelCase")]
pub enum Event {
    Pin { pin: String },
    PairingEnded,
    StatusChanged,
    Stats { stats: HostStats },
    Update { info: Value },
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

pub type Handler = Arc<dyn Fn(Request) -> Reply + Send + Sync>;

/// The windows listening to the host's events.
#[derive(Default)]
pub struct Subscribers(Mutex<Vec<TcpStream>>);

impl Subscribers {
    /// A window that does not read within a second is dropped: the host never waits for it.
    pub fn send(&self, event: &Event) {
        let Ok(mut line) = serde_json::to_string(event) else {
            return;
        };
        line.push('\n');
        let mut streams = self.0.lock().unwrap_or_else(|e| e.into_inner());
        streams.retain_mut(|stream| stream.write_all(line.as_bytes()).is_ok());
    }

    pub fn is_empty(&self) -> bool {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).is_empty()
    }

    /// Accepts the subscription under the lock that [`Self::send`] takes: no event slips in
    /// between the window reading the answer and the window being on the list.
    fn add(&self, mut stream: TcpStream) {
        let mut streams = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if stream.set_write_timeout(Some(EVENT_TIMEOUT)).is_ok() && write_line(&mut stream, &Reply::Done).is_ok() {
            streams.push(stream);
        }
    }
}

/// Answers until the process ends. `share` opens `path` to the users who may drive the host.
pub fn serve(
    path: &Path,
    handler: Handler,
    subscribers: Arc<Subscribers>,
    share: impl FnOnce(&Path) -> Result<(), String>,
) -> io::Result<()> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let token = hex(&crypto::random_bytes::<32>());
    let file = ApiFile { port: listener.local_addr()?.port(), token: token.clone() };
    write_file(path, serde_json::to_string(&file).map_err(io::Error::other)?.as_bytes())?;
    share(path).map_err(io::Error::other)?;
    let token = Arc::new(token);
    thread::Builder::new().name("miroar-agent-api".into()).spawn(move || {
        for stream in listener.incoming().flatten() {
            let (token, handler, subscribers) = (token.clone(), handler.clone(), subscribers.clone());
            let _ = thread::Builder::new()
                .name("miroar-agent-request".into())
                .spawn(move || answer(stream, &token, handler.as_ref(), &subscribers));
        }
    })?;
    Ok(())
}

fn answer(
    mut stream: TcpStream,
    token: &str,
    handler: &(dyn Fn(Request) -> Reply + Send + Sync),
    subscribers: &Subscribers,
) {
    let _ = stream.set_read_timeout(Some(REQUEST_TIMEOUT));
    let reply = match read_line(&stream).and_then(|line| parse_request(&line, token)) {
        Ok(Request::Subscribe) => return subscribers.add(stream),
        Ok(request) => handler(request),
        Err(message) => {
            log::warn!("Request from the window refused: {message}");
            Reply::failed("unknown", message)
        }
    };
    let _ = write_line(&mut stream, &reply);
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
    if line.ends_with('\n') { Ok(line) } else { Err("cut off".to_owned()) }
}

fn write_line(stream: &mut TcpStream, value: &impl Serialize) -> io::Result<()> {
    let mut line = serde_json::to_string(value).map_err(io::Error::other)?;
    line.push('\n');
    stream.write_all(line.as_bytes())
}

/// Written aside then renamed: a window never reads half a file.
fn write_file(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let temp = path.with_extension("json.tmp");
    let mut file = fs::File::create(&temp)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        file.set_permissions(fs::Permissions::from_mode(0o600))?;
    }
    file.write_all(bytes)?;
    drop(file);
    fs::rename(&temp, path)
}

fn connect(path: &Path, request: &Request) -> Result<TcpStream, String> {
    let file = fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let file: ApiFile = serde_json::from_str(&file).map_err(|error| format!("{}: {error}", path.display()))?;
    let mut stream =
        TcpStream::connect((Ipv4Addr::LOCALHOST, file.port)).map_err(|error| format!("host service: {error}"))?;
    stream.set_read_timeout(Some(REPLY_TIMEOUT)).map_err(|error| error.to_string())?;
    write_line(&mut stream, &Envelope { token: file.token, request: request.clone() })
        .map_err(|error| error.to_string())?;
    Ok(stream)
}

/// Sends a request to the agent and waits for its reply. `Err`: the agent does not answer.
pub fn call(path: &Path, request: &Request) -> Result<Reply, String> {
    let stream = connect(path, request)?;
    let line = read_line(&stream)?;
    serde_json::from_str(&line).map_err(|error| format!("invalid reply: {error}"))
}

/// The agent's events, until it stops or the connection drops.
pub fn subscribe(path: &Path) -> Result<impl Iterator<Item = Event>, String> {
    let stream = connect(path, &Request::Subscribe)?;
    stream.set_read_timeout(None).map_err(|error| error.to_string())?;
    let mut reader = BufReader::new(stream);
    let mut first = String::new();
    reader.read_line(&mut first).map_err(|error| error.to_string())?;
    if !matches!(serde_json::from_str::<Reply>(&first), Ok(Reply::Done)) {
        return Err(format!("subscription refused: {}", first.trim()));
    }
    Ok(reader.lines().map_while(Result::ok).filter_map(|line| serde_json::from_str(&line).ok()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("miroar-agent-test-{}-{name}", std::process::id())).join("agent.json")
    }

    fn start(name: &str, subscribers: Arc<Subscribers>) -> PathBuf {
        let path = temp_path(name);
        let handler: Handler = Arc::new(|request| match request {
            Request::ForgetClient { id } => Reply::failed("unknown", id),
            Request::Pin => Reply::Pin { pin: Some("1234".into()) },
            _ => Reply::Done,
        });
        serve(&path, handler, subscribers, |_| Ok(())).unwrap();
        path
    }

    #[test]
    fn requests_reach_the_agent() {
        let path = start("call", Arc::default());
        assert_eq!(call(&path, &Request::Pin).unwrap(), Reply::Pin { pin: Some("1234".into()) });
        assert_eq!(call(&path, &Request::ForgetClient { id: "mac".into() }).unwrap(), Reply::failed("unknown", "mac"));
        let settings = ServerConfig { port: 5000, ..ServerConfig::default() };
        assert_eq!(call(&path, &Request::ApplySettings { settings }).unwrap(), Reply::Done);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn events_reach_the_window() {
        let subscribers = Arc::new(Subscribers::default());
        let path = start("events", subscribers.clone());
        let mut events = subscribe(&path).unwrap();
        subscribers.send(&Event::Pin { pin: "5678".into() });
        subscribers.send(&Event::StatusChanged);
        assert_eq!(events.next(), Some(Event::Pin { pin: "5678".into() }));
        assert_eq!(events.next(), Some(Event::StatusChanged));
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn a_wrong_token_is_refused() {
        let path = start("token", Arc::default());
        let file: ApiFile = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        let forged = ApiFile { port: file.port, token: "0".repeat(file.token.len()) };
        fs::write(&path, serde_json::to_string(&forged).unwrap()).unwrap();
        assert!(matches!(call(&path, &Request::Pin).unwrap(), Reply::Failed { .. }));
        assert!(subscribe(&path).is_err());
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn without_an_agent_nothing_answers() {
        assert!(call(&temp_path("none"), &Request::Status).is_err());
    }
}
