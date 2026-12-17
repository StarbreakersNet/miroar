import type { DecoderCapabilities, VideoFormat } from "@/types/Video";

export interface AppInfo {
  version: string;
  os: string;
  capabilities: DecoderCapabilities;
  defaultFormat: VideoFormat;
}

export type CommandErrorKind =
  | "invalidAddress"
  | "unreachable"
  | "cancelled"
  | "wrongPin"
  | "notPaired"
  | "busy"
  | "authFailed"
  | "versionMismatch"
  | "captureFailed"
  | "encoderFailed"
  | "streamEnded"
  | "protocol"
  | "output"
  | "unknown";

export interface CommandError {
  kind: CommandErrorKind;
  message: string;
}
