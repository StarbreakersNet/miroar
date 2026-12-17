import { defineStore } from "pinia";
import { ref } from "vue";
import { clientCore, isCommandError } from "@/utils/clientCore";
import { MAX_LOG_ENTRIES } from "@/utils/logs";
import type { CommandErrorKind } from "@/types/App";
import type { LogCursor, LogEntry, LogQuery, LogSide } from "@/types/Log";

export interface LogTab {
  entries: LogEntry[];
  older: LogCursor | null;
  newer: LogCursor | null;
  isLoaded: boolean;
  error?: CommandErrorKind;
}

function emptyTab(): LogTab {
  return { entries: [], older: null, newer: null, isLoaded: false };
}

// Pages of the log files, read only while the Logs page is open
export const useLogsStore = defineStore("logs", () => {
  const tabs = ref<Record<LogSide, LogTab>>({ client: emptyTab(), host: emptyTab() });

  async function read(side: LogSide, query: LogQuery) {
    try {
      const page = await clientCore.readLogs(side, query);
      tabs.value[side].error = undefined;
      return page;
    } catch (error) {
      tabs.value[side].error = isCommandError(error) ? error.kind : "unknown";
      return undefined;
    }
  }

  /** The last lines, and where the live tail starts */
  async function loadLatest(side: LogSide) {
    const page = await read(side, { type: "before", cursor: null });
    if (page) {
      tabs.value[side] = { ...tabs.value[side], ...page, isLoaded: true };
    }
    tabs.value[side].isLoaded = true;
  }

  async function loadOlder(side: LogSide) {
    const tab = tabs.value[side];
    if (tab.older) {
      const page = await read(side, { type: "before", cursor: tab.older });
      if (page) {
        tab.entries = [...page.entries, ...tab.entries];
        tab.older = page.older;
      }
    }
  }

  /** Returns `true` when new lines arrived */
  async function poll(side: LogSide) {
    const tab = tabs.value[side];
    if (!tab.newer) {
      await loadLatest(side);
      return tabs.value[side].entries.length > 0;
    }
    const page = await read(side, { type: "after", cursor: tab.newer });
    if (!page) {
      return false;
    }
    tab.newer = page.newer ?? tab.newer;
    if (page.entries.length) {
      tab.entries.push(...page.entries);
      if (tab.entries.length > MAX_LOG_ENTRIES) {
        tab.entries.splice(0, tab.entries.length - MAX_LOG_ENTRIES);
        tab.older = null;
      }
    }
    return page.entries.length > 0;
  }

  function reset(side: LogSide) {
    tabs.value[side] = emptyTab();
  }

  return { tabs, loadLatest, loadOlder, poll, reset };
});
