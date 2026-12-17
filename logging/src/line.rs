//! One log line: `2026-12-17 10:45:47.123 INFO  capture    Capturing display 0`.
//! Local time to the millisecond, aligned level and module, then the message on a single line.

use miroar_protocol::logs::{LogEntry, LogLevel};

const TARGET_WIDTH: usize = 10;
/// Keeps a line readable, and a history page always holds several lines.
pub const MAX_MESSAGE_BYTES: usize = 2000;
/// A multi-line message is written on one line: history is read line by line.
const NEWLINE_MARK: &str = " ⏎ ";
const DIM: &str = "\x1b[2m";
const RESET: &str = "\x1b[0m";
const CYAN: &str = "\x1b[36m";

pub fn level_of(level: log::Level) -> LogLevel {
    match level {
        log::Level::Error => LogLevel::Error,
        log::Level::Warn => LogLevel::Warn,
        log::Level::Info => LogLevel::Info,
        log::Level::Debug => LogLevel::Debug,
        log::Level::Trace => LogLevel::Trace,
    }
}

/// `miroar_server::windows::capture` becomes `capture`; a crate root is named after its role.
pub fn short_target(target: &str) -> &str {
    let (krate, path) = target.split_once("::").unwrap_or((target, ""));
    if !krate.starts_with("miroar") {
        return krate;
    }
    match path.rsplit("::").next().filter(|module| !module.is_empty()) {
        Some(module) => module,
        None => match krate {
            "miroar_server" => "host",
            "miroar_client_core" => "client",
            "miroar" => "app",
            other => other.trim_start_matches("miroar_"),
        },
    }
}

pub fn format(time: &str, level: LogLevel, target: &str, message: &str) -> String {
    format!("{time} {:<5} {target:<TARGET_WIDTH$} {}\n", level.label(), one_line(message))
}

/// The same line with ANSI colors, for a terminal: dimmed time, colored level, cyan module.
pub fn format_colored(time: &str, level: LogLevel, target: &str, message: &str) -> String {
    format!(
        "{DIM}{time}{RESET} {}{:<5}{RESET} {CYAN}{target:<TARGET_WIDTH$}{RESET} {}\n",
        level_color(level),
        level.label(),
        one_line(message)
    )
}

fn level_color(level: LogLevel) -> &'static str {
    match level {
        LogLevel::Error => "\x1b[1;31m",
        LogLevel::Warn => "\x1b[1;33m",
        LogLevel::Info => "\x1b[32m",
        LogLevel::Debug => "\x1b[34m",
        LogLevel::Trace => DIM,
    }
}

fn one_line(message: &str) -> String {
    let mut message = message.replace("\r\n", NEWLINE_MARK).replace(['\n', '\r'], NEWLINE_MARK);
    if message.len() > MAX_MESSAGE_BYTES {
        let mut end = MAX_MESSAGE_BYTES;
        while !message.is_char_boundary(end) {
            end -= 1;
        }
        message.truncate(end);
        message.push('…');
    }
    message
}

/// A line without this format (hand-written, truncated) is kept whole as the message.
pub fn parse(line: &str) -> LogEntry {
    parse_fields(line).unwrap_or_else(|| LogEntry {
        time: String::new(),
        level: LogLevel::Info,
        target: String::new(),
        message: line.to_owned(),
    })
}

fn parse_fields(line: &str) -> Option<LogEntry> {
    let mut rest = line;
    let mut next = || {
        let trimmed = rest.trim_start_matches(' ');
        let end = trimmed.find(' ').unwrap_or(trimmed.len());
        rest = &trimmed[end..];
        Some(&trimmed[..end]).filter(|field| !field.is_empty())
    };
    let (date, clock, level, target) = (next()?, next()?, next()?, next()?);
    let level = LogLevel::from_label(level)?;
    if date.len() != 10 || !date.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let message = rest.strip_prefix(' ').unwrap_or(rest).trim_start_matches(' ');
    Some(LogEntry { time: format!("{date} {clock}"), level, target: target.to_owned(), message: message.to_owned() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_only_wrap_the_fields() {
        let colored = format_colored("2026-12-17 10:45:47.123", LogLevel::Warn, "capture", "Display lost");
        let mut plain = String::new();
        let mut rest = colored.as_str();
        while let Some(start) = rest.find('\x1b') {
            plain.push_str(&rest[..start]);
            rest = &rest[start + rest[start..].find('m').expect("escape ends with m") + 1..];
        }
        plain.push_str(rest);
        assert_eq!(plain, format("2026-12-17 10:45:47.123", LogLevel::Warn, "capture", "Display lost"));
        assert!(colored.contains("\x1b[1;33mWARN \x1b[0m"));
    }

    #[test]
    fn lines_are_aligned_and_read_back() {
        let line = format("2026-12-17 10:45:47.123", LogLevel::Info, "capture", "Capturing display 0");
        assert_eq!(line, "2026-12-17 10:45:47.123 INFO  capture    Capturing display 0\n");
        let entry = parse(line.trim_end());
        assert_eq!(entry.time, "2026-12-17 10:45:47.123");
        assert_eq!(entry.level, LogLevel::Info);
        assert_eq!(entry.target, "capture");
        assert_eq!(entry.message, "Capturing display 0");
    }

    #[test]
    fn a_long_target_pushes_the_message_aside() {
        let line = format("2026-12-17 10:45:47.123", LogLevel::Warn, "a-very-long-target", "x");
        assert_eq!(parse(line.trim_end()).target, "a-very-long-target");
        assert_eq!(parse(line.trim_end()).message, "x");
    }

    #[test]
    fn a_message_stays_on_one_line() {
        let line = format("2026-12-17 10:45:47.123", LogLevel::Error, "host", "panic\nat line 3");
        assert_eq!(line.matches('\n').count(), 1);
        assert_eq!(parse(line.trim_end()).message, "panic ⏎ at line 3");
    }

    #[test]
    fn a_long_message_is_cut() {
        let line = format("2026-12-17 10:45:47.123", LogLevel::Info, "host", &"é".repeat(MAX_MESSAGE_BYTES));
        assert!(line.len() < MAX_MESSAGE_BYTES + 64);
        assert!(line.trim_end().ends_with('…'));
    }

    #[test]
    fn a_foreign_line_is_kept_whole() {
        let entry = parse("thread 'main' panicked");
        assert_eq!(entry.message, "thread 'main' panicked");
        assert_eq!(entry.target, "");
    }

    #[test]
    fn targets_are_shortened() {
        assert_eq!(short_target("miroar_server::windows::capture"), "capture");
        assert_eq!(short_target("miroar_server"), "host");
        assert_eq!(short_target("miroar"), "app");
        assert_eq!(short_target("miroar_update"), "update");
        assert_eq!(short_target("tauri::manager"), "tauri");
    }
}
