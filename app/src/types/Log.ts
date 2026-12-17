export type LogLevel = "error" | "warn" | "info" | "debug" | "trace";

export type LogSide = "client" | "host";

export interface LogEntry {
  time: string;
  level: LogLevel;
  target: string;
  message: string;
}

export interface LogCursor {
  file: string;
  offset: number;
}

export type LogQuery =
  { type: "before"; cursor: LogCursor | null } | { type: "after"; cursor: LogCursor };

export interface LogPage {
  entries: LogEntry[];
  older: LogCursor | null;
  newer: LogCursor | null;
}
