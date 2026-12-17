//! Log lines read back from one side's log files, for the client's Logs page.
//!
//! A cursor is a byte position in one file: the host and the client keep several
//! files, rotated daily and by size, and a page can span more than one.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LogLevel {
    Error,
    Warn,
    Info,
    Debug,
    Trace,
}

impl LogLevel {
    pub fn label(self) -> &'static str {
        match self {
            Self::Error => "ERROR",
            Self::Warn => "WARN",
            Self::Info => "INFO",
            Self::Debug => "DEBUG",
            Self::Trace => "TRACE",
        }
    }

    pub fn from_label(label: &str) -> Option<Self> {
        [Self::Error, Self::Warn, Self::Info, Self::Debug, Self::Trace].into_iter().find(|level| level.label() == label)
    }
}

/// One log line. `time` is the writer's local time, as written: `2026-12-17 10:45:47.123`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LogEntry {
    pub time: String,
    pub level: LogLevel,
    pub target: String,
    pub message: String,
}

/// Position just before a line, in a file of the log folder (file name only, never a path).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LogCursor {
    pub file: String,
    pub offset: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum LogQuery {
    /// The lines just before `cursor`, or the last lines when it is absent.
    Before { cursor: Option<LogCursor> },
    /// The lines written after `cursor`: the live tail.
    After { cursor: LogCursor },
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LogPage {
    /// Oldest first.
    pub entries: Vec<LogEntry>,
    /// Where to ask for older lines; absent once the oldest file has been read.
    pub older: Option<LogCursor>,
    /// Where to ask for newer lines.
    pub newer: Option<LogCursor>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_round_trip_through_their_label() {
        for level in [LogLevel::Error, LogLevel::Warn, LogLevel::Info, LogLevel::Debug, LogLevel::Trace] {
            assert_eq!(LogLevel::from_label(level.label()), Some(level));
        }
        assert_eq!(LogLevel::from_label("NOTICE"), None);
    }

    #[test]
    fn queries_are_tagged_json() {
        let json = serde_json::to_string(&LogQuery::Before { cursor: None }).unwrap();
        assert_eq!(json, r#"{"type":"before","cursor":null}"#);
    }
}
