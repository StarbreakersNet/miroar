import { describe, expect, it } from "vitest";
import { countByLevel, filterLogEntries, logEntryText } from "@/utils/logs";
import type { LogEntry } from "@/types/Log";

const ENTRIES: LogEntry[] = [
  {
    time: "2026-12-17 10:45:47.123",
    level: "info",
    target: "capture",
    message: "Capturing display 0",
  },
  {
    time: "2026-12-17 10:45:48.000",
    level: "warn",
    target: "stream",
    message: "Cannot send frame 12",
  },
  { time: "2026-12-17 10:45:49.000", level: "trace", target: "decoder", message: "Frame 13" },
];

describe("logs", () => {
  it("filters by level, trace going with debug", () => {
    expect(filterLogEntries(ENTRIES, ["debug"], "")).toEqual([ENTRIES[2]]);
    expect(filterLogEntries(ENTRIES, ["info", "warn"], "")).toHaveLength(2);
  });

  it("searches the message and the module, ignoring case", () => {
    expect(filterLogEntries(ENTRIES, ["info", "warn", "debug"], "FRAME")).toHaveLength(2);
    expect(filterLogEntries(ENTRIES, ["info", "warn", "debug"], "capture")).toEqual([ENTRIES[0]]);
  });

  it("counts lines per level", () => {
    expect(countByLevel(ENTRIES)).toMatchObject({ info: 1, warn: 1, debug: 1, error: 0 });
  });

  it("copies lines in the file format", () => {
    expect(logEntryText(ENTRIES[0])).toBe(
      "2026-12-17 10:45:47.123 INFO  capture    Capturing display 0"
    );
  });
});
