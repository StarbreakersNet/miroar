import type { DecoderCapabilities, VideoFormat } from "@/types/Video";

export interface AppInfo {
  version: string;
  os: string;
  capabilities: DecoderCapabilities;
  defaultFormat: VideoFormat;
  logDir: string | null;
}

export type CommandErrorKind =
  | "invalidAddress"
  | "unreachable"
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
  | "unknown";

export interface CommandError {
  kind: CommandErrorKind;
  message: string;
}
