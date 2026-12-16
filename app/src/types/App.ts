import type { DecoderCapabilities, VideoFormat } from "@/types/Video";

export interface AppInfo {
  version: string;
  os: string;
  capabilities: DecoderCapabilities;
  defaultFormat: VideoFormat;
}

export type CommandErrorKind = "invalidAddress";

export interface CommandError {
  kind: CommandErrorKind;
  message: string;
}
