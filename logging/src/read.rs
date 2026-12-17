//! Reads the history by pages, backwards (older lines) or forwards (live tail),
//! across files.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};

use miroar_protocol::logs::{LogCursor, LogEntry, LogPage, LogQuery};

use crate::files::{LogDir, file_len};
use crate::line;

pub fn read(dir: &LogDir, query: &LogQuery, max_bytes: usize) -> LogPage {
    let files = dir.list();
    match query {
        LogQuery::Before { cursor: Some(cursor) } => before(dir, &files, cursor.clone(), max_bytes),
        LogQuery::Before { cursor: None } => match end(dir, &files) {
            Some(end) => LogPage { newer: Some(end.clone()), ..before(dir, &files, end, max_bytes) },
            None => LogPage::default(),
        },
        LogQuery::After { cursor } => after(dir, &files, cursor, max_bytes),
    }
}

/// End of the last complete line of the newest file.
fn end(dir: &LogDir, files: &[String]) -> Option<LogCursor> {
    let file = files.last()?;
    let len = file_len(&dir.path(file));
    let tail_start = len.saturating_sub(line::MAX_MESSAGE_BYTES as u64 * 2);
    let tail = read_range(dir, file, tail_start, len);
    let complete = tail.iter().rposition(|&byte| byte == b'\n').map_or(tail_start, |at| tail_start + at as u64 + 1);
    Some(LogCursor { file: file.clone(), offset: complete })
}

fn before(dir: &LogDir, files: &[String], mut cursor: LogCursor, max_bytes: usize) -> LogPage {
    let mut chunks: Vec<Vec<LogEntry>> = Vec::new();
    let mut budget = max_bytes as u64;
    let older = loop {
        let Some(index) = files.iter().position(|file| *file == cursor.file) else {
            break None;
        };
        let wanted_start = cursor.offset.saturating_sub(budget);
        let bytes = read_range(dir, &cursor.file, wanted_start, cursor.offset);
        let skip = if wanted_start == 0 {
            0
        } else {
            bytes.iter().position(|&byte| byte == b'\n').map_or(bytes.len(), |at| at + 1)
        };
        let start = wanted_start + skip as u64;
        chunks.push(parse_lines(&bytes[skip..]));
        budget -= cursor.offset - start;
        if start > 0 {
            break Some(LogCursor { file: cursor.file, offset: start });
        }
        let Some(previous) = index.checked_sub(1).map(|index| &files[index]) else {
            break None;
        };
        cursor = LogCursor { file: previous.clone(), offset: file_len(&dir.path(previous)) };
    };
    LogPage { entries: chunks.into_iter().rev().flatten().collect(), older, newer: None }
}

fn after(dir: &LogDir, files: &[String], cursor: &LogCursor, max_bytes: usize) -> LogPage {
    let Some(mut index) =
        files.iter().position(|file| *file == cursor.file).or_else(|| first_after(dir, files, cursor))
    else {
        return LogPage { newer: Some(cursor.clone()), ..LogPage::default() };
    };
    let mut offset = if files[index] == cursor.file { cursor.offset } else { 0 };
    let mut entries = Vec::new();
    let mut budget = max_bytes as u64;
    loop {
        let file = &files[index];
        let len = file_len(&dir.path(file));
        let bytes = read_range(dir, file, offset, len.min(offset + budget));
        let has_newer_file = index + 1 < files.len();
        let complete = match bytes.iter().rposition(|&byte| byte == b'\n') {
            // The logger has moved on from this file: its end will never be completed, take it as is.
            _ if has_newer_file && offset + bytes.len() as u64 == len => bytes.len(),
            Some(at) => at + 1,
            None => 0,
        };
        entries.extend(parse_lines(&bytes[..complete]));
        offset += complete as u64;
        budget -= complete as u64;
        if offset < len || !has_newer_file || budget == 0 {
            break;
        }
        index += 1;
        offset = 0;
    }
    LogPage { entries, older: None, newer: Some(LogCursor { file: files[index].clone(), offset }) }
}

/// The cursor's file was pruned: the tail resumes at the first newer file.
fn first_after(dir: &LogDir, files: &[String], cursor: &LogCursor) -> Option<usize> {
    let key = dir.key_of(&cursor.file)?;
    files.iter().position(|file| dir.key_of(file).is_some_and(|other| other > key))
}

fn read_range(dir: &LogDir, file: &str, start: u64, end: u64) -> Vec<u8> {
    let mut bytes = Vec::new();
    if end > start
        && let Ok(mut handle) = File::open(dir.path(file))
        && handle.seek(SeekFrom::Start(start)).is_ok()
    {
        let _ = handle.take(end - start).read_to_end(&mut bytes);
    }
    bytes
}

fn parse_lines(bytes: &[u8]) -> Vec<LogEntry> {
    String::from_utf8_lossy(bytes).lines().filter(|text| !text.trim().is_empty()).map(line::parse).collect()
}

#[cfg(test)]
mod tests {
    use std::fs;

    use miroar_protocol::logs::LogLevel;

    use super::*;
    use crate::files::tests::temp_dir;

    fn line(index: usize) -> String {
        line::format("2026-12-17 10:00:00.000", LogLevel::Info, "test", &format!("line {index}"))
    }

    fn messages(page: &LogPage) -> Vec<String> {
        page.entries.iter().map(|entry| entry.message.clone()).collect()
    }

    fn write_file(dir: &LogDir, name: &str, lines: std::ops::Range<usize>) {
        fs::write(dir.path(name), lines.map(line).collect::<String>()).unwrap();
    }

    #[test]
    fn an_empty_directory_has_no_lines() {
        let dir = temp_dir("read-empty");
        assert_eq!(read(&dir, &LogQuery::Before { cursor: None }, 4096), LogPage::default());
    }

    #[test]
    fn history_is_read_backwards_across_files() {
        let dir = temp_dir("read-back");
        write_file(&dir, "host-2026-12-16.log", 0..100);
        write_file(&dir, "host-2026-12-17.log", 100..110);
        let line_len = line(100).len();

        let last = read(&dir, &LogQuery::Before { cursor: None }, 30 * line_len);
        assert_eq!(messages(&last).first().map(String::as_str), Some("line 80"));
        assert_eq!(messages(&last).last().map(String::as_str), Some("line 109"));
        assert_eq!(last.newer, Some(LogCursor { file: "host-2026-12-17.log".into(), offset: 10 * line_len as u64 }));

        let mut seen = messages(&last);
        let mut older = last.older;
        while let Some(cursor) = older {
            let page = read(&dir, &LogQuery::Before { cursor: Some(cursor) }, 30 * line_len);
            seen.splice(0..0, messages(&page));
            older = page.older;
        }
        assert_eq!(seen, (0..110).map(|index| format!("line {index}")).collect::<Vec<_>>());
    }

    #[test]
    fn the_tail_follows_new_lines_and_new_files() {
        let dir = temp_dir("read-tail");
        write_file(&dir, "host-2026-12-17.log", 0..3);
        let end = read(&dir, &LogQuery::Before { cursor: None }, 4096).newer.unwrap();

        let nothing = read(&dir, &LogQuery::After { cursor: end.clone() }, 4096);
        assert!(nothing.entries.is_empty());
        assert_eq!(nothing.newer, Some(end.clone()));

        let mut text = fs::read_to_string(dir.path("host-2026-12-17.log")).unwrap();
        text.push_str(&line(3));
        text.push_str("2026-12-17 10:00:00.000 INFO  test       half wri");
        fs::write(dir.path("host-2026-12-17.log"), &text).unwrap();
        let page = read(&dir, &LogQuery::After { cursor: end }, 4096);
        assert_eq!(messages(&page), ["line 3"]);

        write_file(&dir, "host-2026-12-17.1.log", 4..6);
        let page = read(&dir, &LogQuery::After { cursor: page.newer.unwrap() }, 4096);
        assert_eq!(messages(&page), ["half wri", "line 4", "line 5"]);
        assert_eq!(page.newer.unwrap().file, "host-2026-12-17.1.log");
    }

    #[test]
    fn a_pruned_file_resumes_at_the_next_one() {
        let dir = temp_dir("read-pruned");
        write_file(&dir, "host-2026-12-17.log", 0..2);
        let cursor = LogCursor { file: "host-2026-12-15.log".into(), offset: 999 };
        assert_eq!(messages(&read(&dir, &LogQuery::After { cursor }, 4096)), ["line 0", "line 1"]);
    }

    #[test]
    fn a_foreign_file_name_is_never_opened() {
        let dir = temp_dir("read-foreign");
        write_file(&dir, "host-2026-12-17.log", 0..2);
        let cursor = LogCursor { file: "../../etc/passwd".into(), offset: 0 };
        let page = read(&dir, &LogQuery::Before { cursor: Some(cursor) }, 4096);
        assert!(page.entries.is_empty());
    }
}
