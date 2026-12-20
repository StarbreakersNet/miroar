import type { DecoderCapabilities, StreamSettings } from "@/types/Video";

/** One app per system: host mode on Windows, client mode elsewhere */
export type AppMode = "host" | "client";

export interface AppInfo {
  version: string;
  mode: AppMode;
  os: string;
  capabilities: DecoderCapabilities;
  defaultSettings: StreamSettings;
  logDir: string | null;
}

export type CommandErrorKind =
  | "invalidAddress"
  | "unreachable"
  | "timedOut"
  | "interfaceMissing"
  | "cancelled"
  | "wrongPin"
  | "pairingLocked"
  | "notPaired"
  | "busy"
  | "authFailed"
  | "versionMismatch"
  | "captureFailed"
  | "encoderFailed"
  | "streamEnded"
  | "protocol"
  | "output"
  | "updateFailed"
  | "notConnected"
  | "hostLogsUnavailable"
  | "hostBusy"
  | "saveFailed"
  | "startAtLoginFailed"
  | "bootFailed"
  | "elevationCancelled"
  | "serviceUnreachable"
  | "notWatching"
  | "hostUpdateUnavailable"
  | "noCommand"
  | "unknown";

export interface CommandError {
  kind: CommandErrorKind;
  message: string;
}
