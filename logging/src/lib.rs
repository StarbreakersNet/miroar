//! Miroar logging, shared by the host and the client.
//!
//! `log::info!` and friends never block: the line goes to a thread that writes it
//! to the day's file and to stderr, in color on a terminal. If that thread falls
//! behind, the line is dropped rather than slowing the stream down. [`read`] reads
//! the history back for the client's Logs page.

mod console;
mod files;
mod line;
mod read;

use std::io::Write;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::time::Duration;

use miroar_protocol::logs::{LogLevel, LogPage, LogQuery};

use crate::files::{LogDir, Writer};

const QUEUE: usize = 4096;
const FLUSH_TIMEOUT: Duration = Duration::from_millis(500);
/// Level environment variable: `error`, `warn`, `info` (default), `debug` or `trace`.
const LEVEL_VAR: &str = "MIROAR_LOG";

/// The writing side, which names the files (`host-2026-12-17.log`, `client-…`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Host,
    Client,
    /// The Windows service that starts the host before any sign-in, next to the host's files.
    Service,
}

impl Side {
    fn prefix(self) -> &'static str {
        match self {
            Self::Host => "host",
            Self::Client => "client",
            Self::Service => "service",
        }
    }
}

enum Item {
    Line { time: String, level: LogLevel, target: String, message: String },
    Flush(SyncSender<()>),
}

struct Logger {
    sender: SyncSender<Item>,
    level: log::LevelFilter,
}

static LOGGER: OnceLock<Logger> = OnceLock::new();
static DIR: OnceLock<LogDir> = OnceLock::new();

impl log::Log for Logger {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        // Libraries only log their warnings and errors.
        let level =
            if metadata.target().starts_with("miroar") { self.level } else { self.level.min(log::LevelFilter::Warn) };
        metadata.level() <= level
    }

    fn log(&self, record: &log::Record) {
        if self.enabled(record.metadata()) {
            let _ = self.sender.try_send(Item::Line {
                time: chrono::Local::now().format("%Y-%m-%d %H:%M:%S%.3f").to_string(),
                level: line::level_of(record.level()),
                target: line::short_target(record.target()).to_owned(),
                message: record.args().to_string(),
            });
        }
    }

    fn flush(&self) {
        let (ack, done) = mpsc::sync_channel(1);
        if self.sender.try_send(Item::Flush(ack)).is_ok() {
            let _ = done.recv_timeout(FLUSH_TIMEOUT);
        }
    }
}

/// Log folder: `~/Library/Logs/Miroar` on macOS, `%LOCALAPPDATA%\Miroar\logs` on Windows.
pub fn default_dir() -> Option<PathBuf> {
    if cfg!(target_os = "macos") {
        dirs::home_dir().map(|home| home.join("Library").join("Logs").join("Miroar"))
    } else {
        dirs::data_local_dir().map(|dir| dir.join("Miroar").join("logs"))
    }
}

/// Call once, first thing in `main`. Without a folder, lines only go to stderr.
pub fn init(side: Side, dir: Option<PathBuf>) {
    let level = std::env::var(LEVEL_VAR).ok().and_then(|value| value.parse().ok()).unwrap_or(log::LevelFilter::Info);
    let dir = dir.map(|dir| LogDir { dir, prefix: side.prefix() });
    let (sender, receiver) = mpsc::sync_channel(QUEUE);
    let writer = dir.clone().map(Writer::new);
    let spawned =
        std::thread::Builder::new().name("miroar-log".to_owned()).spawn(move || write_lines(&receiver, writer));
    if spawned.is_err() || LOGGER.set(Logger { sender, level }).is_err() {
        return;
    }
    if let Some(dir) = dir {
        let _ = DIR.set(dir);
    }
    if let Some(logger) = LOGGER.get() {
        let _ = log::set_logger(logger);
        log::set_max_level(level);
    }
    std::panic::set_hook(Box::new(|info| {
        let thread = std::thread::current();
        log::error!("Panic in thread {:?}: {info}", thread.name().unwrap_or("unnamed"));
        flush();
    }));
}

fn write_lines(receiver: &Receiver<Item>, mut writer: Option<Writer>) {
    let mut has_failed = false;
    let is_colored = console::is_color_enabled();
    for item in receiver {
        match item {
            Item::Line { time, level, target, message } => {
                let text = line::format(&time, level, &target, &message);
                let console =
                    if is_colored { line::format_colored(&time, level, &target, &message) } else { text.clone() };
                let _ = std::io::stderr().write_all(console.as_bytes());
                if let Some(writer) = writer.as_mut() {
                    let result = writer.write(&time[..10], &text);
                    if let (Err(error), false) = (result, has_failed) {
                        let _ = writeln!(std::io::stderr(), "Cannot write the log file: {error}");
                        has_failed = true;
                    }
                }
            }
            Item::Flush(ack) => {
                let _ = ack.send(());
            }
        }
    }
}

/// Waits until the lines logged so far are written: call before exiting.
pub fn flush() {
    if let Some(logger) = LOGGER.get() {
        log::Log::flush(logger);
    }
}

pub fn dir() -> Option<PathBuf> {
    DIR.get().map(|dir| dir.dir.clone())
}

/// A page of this side's history, holding at most `max_bytes` of lines.
pub fn read(query: &LogQuery, max_bytes: usize) -> LogPage {
    DIR.get().map(|dir| read::read(dir, query, max_bytes)).unwrap_or_default()
}
