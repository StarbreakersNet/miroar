import { invoke } from "@tauri-apps/api/core";
import type { AppInfo, CommandError } from "@/types/App";
import type { HostEntry } from "@/types/Host";

export const clientCore = {
  appInfo: () => invoke<AppInfo>("app_info"),
  listHosts: () => invoke<HostEntry[]>("list_hosts"),
  addHost: (name: string, address: string) => invoke<HostEntry[]>("add_host", { name, address }),
  removeHost: (address: string) => invoke<HostEntry[]>("remove_host", { address }),
};

export function isCommandError(error: unknown): error is CommandError {
  return typeof (error as CommandError)?.kind === "string";
}
