import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { ActionEvent, ActionResult } from "@/types/Action";
import type { AppInfo, CommandError } from "@/types/App";
import type { CaptureInfo, CaptureMode, Captures } from "@/types/Capture";
import type { DiscoveredHost, HostEntry } from "@/types/Host";
import type { CheckReport, HostSettings, HostStats, HostStatus, TrayTexts } from "@/types/Hosting";
import type { LogPage, LogQuery, LogSide } from "@/types/Log";
import type { NetworkInterface } from "@/types/Network";
import type {
  ConnectedInfo,
  PinRequest,
  Reconnecting,
  SessionEvent,
  SessionFailure,
  SessionState,
  StreamTexts,
} from "@/types/Session";
import type { HostUpdate, UpdateInfo } from "@/types/Update";
import type { StreamSettings } from "@/types/Video";

export const clientCore = {
  appInfo: () => invoke<AppInfo>("app_info"),
  listHosts: () => invoke<HostEntry[]>("list_hosts"),
  addHost: (name: string, address: string, serverId: string | null = null) =>
    invoke<HostEntry[]>("add_host", { name, address, serverId }),
  removeHost: (address: string) => invoke<HostEntry[]>("remove_host", { address }),
  chooseHostDisplay: (address: string, display: string | null) =>
    invoke<HostEntry[]>("choose_host_display", { address, display }),
  setHostActionName: (address: string, name: string | null) =>
    invoke<HostEntry[]>("set_host_action_name", { address, name }),
  discoveredHosts: () => invoke<DiscoveredHost[]>("discovered_hosts"),
  searchHosts: () => invoke<void>("search_hosts"),
  listenDiscoveredHosts: (handler: (hosts: DiscoveredHost[]) => void) =>
    listen<DiscoveredHost[]>("hosts-discovered", event => handler(event.payload)),
  listenHosts: (handler: (hosts: HostEntry[]) => void) =>
    listen<HostEntry[]>("hosts-changed", event => handler(event.payload)),
  listCaptures: () => invoke<Captures>("list_captures"),
  addCapture: (device: string) => invoke<Captures>("add_capture", { device }),
  removeCapture: (id: string) => invoke<Captures>("remove_capture", { id }),
  chooseCaptureMode: (id: string, mode: CaptureMode) =>
    invoke<Captures>("choose_capture_mode", { id, mode }),
  listenCaptures: (handler: (captures: Captures) => void) =>
    listen<Captures>("captures-changed", event => handler(event.payload)),
  streamSettings: () => invoke<StreamSettings>("stream_settings"),
  saveStreamSettings: (settings: StreamSettings) =>
    invoke<void>("save_stream_settings", { settings }),
  testAction: (event: ActionEvent, address: string) =>
    invoke<ActionResult>("test_action", { event, address }),
  findBaskul: () => invoke<string | null>("find_baskul"),
  networkInterfaces: () => invoke<NetworkInterface[]>("network_interfaces"),
  connect: (address: string) => invoke<void>("connect", { address }),
  watchCapture: (id: string) => invoke<void>("watch_capture", { id }),
  sessionState: () => invoke<SessionState>("session_state"),
  setStreamTexts: (texts: StreamTexts) => invoke<void>("set_stream_texts", { texts }),
  submitPin: (pin: string | null) => invoke<void>("submit_pin", { pin }),
  disconnect: () => invoke<void>("disconnect"),
  readLogs: (side: LogSide, query: LogQuery) => invoke<LogPage>("read_logs", { side, query }),
  listenPinRequests: (handler: (request: PinRequest) => void) =>
    listen<PinRequest>("session-pin-requested", event => handler(event.payload)),
  listenSessionEvents: (handler: (event: SessionEvent) => void) =>
    listen<SessionEvent>("session-event", event => handler(event.payload)),
  listenSessionConnecting: (handler: (address: string) => void) =>
    listen<string>("session-connecting", event => handler(event.payload)),
  listenSessionConnected: (handler: (info: ConnectedInfo) => void) =>
    listen<ConnectedInfo>("session-connected", event => handler(event.payload)),
  listenCaptureOpening: (handler: (id: string) => void) =>
    listen<string>("session-capture-opening", event => handler(event.payload)),
  listenCaptureOpened: (handler: (info: CaptureInfo) => void) =>
    listen<CaptureInfo>("session-capture-opened", event => handler(event.payload)),
  listenSessionFailed: (handler: (failure: SessionFailure) => void) =>
    listen<SessionFailure>("session-failed", event => handler(event.payload)),
  updateInfo: () => invoke<UpdateInfo>("update_info"),
  checkUpdate: () => invoke<UpdateInfo>("update_check"),
  installUpdate: () => invoke<void>("update_install"),
  listenUpdates: (handler: (info: UpdateInfo) => void) =>
    listen<UpdateInfo>("update-state", event => handler(event.payload)),
  updateHost: (withClient: boolean) => invoke<void>("update_host", { withClient }),
  listenHostUpdate: (handler: (update: HostUpdate) => void) =>
    listen<HostUpdate>("session-host-update", event => handler(event.payload)),
  listenReconnecting: (handler: (reconnecting: Reconnecting | null) => void) =>
    listen<Reconnecting | null>("session-reconnecting", event => handler(event.payload)),
  // Host mode
  hostStatus: () => invoke<HostStatus>("host_status"),
  hostSettings: () => invoke<HostSettings>("host_settings"),
  hostDefaultSettings: () => invoke<HostSettings>("host_default_settings"),
  hostPin: () => invoke<string | null>("host_pin"),
  hostNetworkInterfaces: () => invoke<NetworkInterface[]>("host_network_interfaces"),
  saveHostSettings: (settings: HostSettings) =>
    invoke<HostSettings>("save_host_settings", { settings }),
  retryListening: () => invoke<void>("host_retry_listening"),
  forgetClient: (id: string) => invoke<void>("host_forget_client", { id }),
  checkHost: () => invoke<CheckReport>("host_check"),
  setTrayTexts: (texts: TrayTexts) => invoke<void>("set_tray_texts", { texts }),
  listenHostPin: (handler: (pin: string) => void) =>
    listen<string>("host-pin", event => handler(event.payload)),
  listenPairingEnded: (handler: () => void) => listen("host-pairing-ended", () => handler()),
  listenHostStatus: (handler: () => void) => listen("host-status-changed", () => handler()),
  listenStreamSettings: (handler: (settings: StreamSettings) => void) =>
    listen<StreamSettings>("stream-settings-changed", event => handler(event.payload)),
  listenHostStats: (handler: (stats: HostStats) => void) =>
    listen<HostStats>("host-stats", event => handler(event.payload)),
};

export function isCommandError(error: unknown): error is CommandError {
  return typeof (error as CommandError)?.kind === "string";
}
