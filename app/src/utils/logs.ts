import type { LogEntry, LogLevel } from "@/types/Log";

/** Levels offered as filters: `trace` goes with `debug` */
export const LOG_LEVELS: LogLevel[] = ["error", "warn", "info", "debug"];

/** Beyond this, the oldest loaded lines are dropped */
export const MAX_LOG_ENTRIES = 50_000;

export function levelGroup(level: LogLevel): LogLevel {
  return level === "trace" ? "debug" : level;
}

export function filterLogEntries(entries: LogEntry[], levels: LogLevel[], search: string) {
  const needle = search.trim().toLowerCase();
  return entries.filter(
    entry =>
      levels.includes(levelGroup(entry.level)) &&
      (!needle ||
        entry.message.toLowerCase().includes(needle) ||
        entry.target.toLowerCase().includes(needle))
  );
}

export function countByLevel(entries: LogEntry[]) {
  const counts: Record<LogLevel, number> = { error: 0, warn: 0, info: 0, debug: 0, trace: 0 };
  for (const entry of entries) {
    counts[levelGroup(entry.level)] += 1;
  }
  return counts;
}

/** Same format as the files: `2026-12-17 10:45:47.123 INFO  capture    message` */
export function logEntryText(entry: LogEntry) {
  if (!entry.time) {
    return entry.message;
  }
  return `${entry.time} ${entry.level.toUpperCase().padEnd(5)} ${entry.target.padEnd(10)} ${entry.message}`;
}
