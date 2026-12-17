import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { AppInfo, CommandError } from "@/types/App";
import type { DiscoveredHost, HostEntry } from "@/types/Host";
import type { LogPage, LogQuery, LogSide } from "@/types/Log";
import type { ConnectedInfo, PinRequest, SessionEvent } from "@/types/Session";
import type { UpdateInfo } from "@/types/Update";
import type { StreamSettings } from "@/types/Video";

export const clientCore = {
  appInfo: () => invoke<AppInfo>("app_info"),
  listHosts: () => invoke<HostEntry[]>("list_hosts"),
  addHost: (name: string, address: string, serverId: string | null = null) =>
    invoke<HostEntry[]>("add_host", { name, address, serverId }),
  removeHost: (address: string) => invoke<HostEntry[]>("remove_host", { address }),
  chooseHostDisplay: (address: string, display: string | null) =>
    invoke<HostEntry[]>("choose_host_display", { address, display }),
  discoveredHosts: () => invoke<DiscoveredHost[]>("discovered_hosts"),
  listenDiscoveredHosts: (handler: (hosts: DiscoveredHost[]) => void) =>
    listen<DiscoveredHost[]>("hosts-discovered", event => handler(event.payload)),
  listenHosts: (handler: (hosts: HostEntry[]) => void) =>
    listen<HostEntry[]>("hosts-changed", event => handler(event.payload)),
  streamSettings: () => invoke<StreamSettings>("stream_settings"),
  saveStreamSettings: (settings: StreamSettings) =>
    invoke<void>("save_stream_settings", { settings }),
  connect: (address: string) => invoke<ConnectedInfo>("connect", { address }),
  submitPin: (pin: string | null) => invoke<void>("submit_pin", { pin }),
  disconnect: () => invoke<void>("disconnect"),
  readLogs: (side: LogSide, query: LogQuery) => invoke<LogPage>("read_logs", { side, query }),
  listenPinRequests: (handler: (request: PinRequest) => void) =>
    listen<PinRequest>("session-pin-requested", event => handler(event.payload)),
  listenSessionEvents: (handler: (event: SessionEvent) => void) =>
    listen<SessionEvent>("session-event", event => handler(event.payload)),
  updateInfo: () => invoke<UpdateInfo>("update_info"),
  checkUpdate: () => invoke<UpdateInfo>("update_check"),
  installUpdate: () => invoke<void>("update_install"),
  listenUpdates: (handler: (info: UpdateInfo) => void) =>
    listen<UpdateInfo>("update-state", event => handler(event.payload)),
};

export function isCommandError(error: unknown): error is CommandError {
  return typeof (error as CommandError)?.kind === "string";
}
