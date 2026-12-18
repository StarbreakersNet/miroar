import type { CommandError } from "@/types/App";
import type { VideoFormat } from "@/types/Video";

export interface StreamStats {
  fps: number;
  decodedFps: number | null;
  presentedFps: number | null;
  displayHz: number | null;
  bitrateMbps: number;
  framesLost: number;
  framesRecovered: number;
  networkLatencyMs: number | null;
  decodeMs: number | null;
  rttMs: number | null;
  host: HostStats | null;
  audio: AudioStats | null;
}

export interface HostStats {
  screenFps: number | null;
  encodedFps: number;
  encodeUs: number;
  encodeUsMax: number;
  sendUs: number;
  qpAverage: number | null;
  qpMax: number | null;
  hasGpuPriority: boolean;
}

export interface AudioStats {
  bufferMs: number;
  targetMs: number;
  driftPpm: number;
  underruns: number;
  overflows: number;
  packetsLost: number;
  outputMs: number | null;
  arrivalGapMs: number | null;
  renderGapMs: number | null;
}

export type EndReason =
  | { reason: "stopped" }
  | { reason: "serverClosed" }
  | { reason: "serverError"; kind: string }
  | { reason: "windowClosed" }
  | { reason: "networkError"; detail: string };

export type SessionEvent =
  { type: "stats"; stats: StreamStats } | { type: "ended"; end: EndReason };

export type EncoderKind = "nvenc" | "amf" | "qsv" | "testPattern";

export interface EncoderInfo {
  kind: EncoderKind;
  /** Name of the host's GPU, as Windows reports it. */
  gpu: string;
}

/** Why the streamed format is below the one asked for. */
export type FormatLimit =
  | "decoderChroma"
  | "decoderBitDepth"
  | "decoderHdr"
  | "decoderResolution"
  | "decoderFps"
  | "encoderChroma"
  | "encoderBitDepth"
  | "hostDisplaySdr"
  | "hdrCaptureUnavailable";

export interface ConnectedInfo {
  address: string;
  serverName: string;
  format: VideoFormat;
  hasAudio: boolean;
  display: string | null;
  encoder: EncoderInfo | null;
  limits: FormatLimit[];
}

export interface PinRequest {
  address: string;
  hostName: string;
}

/** Where the app's core stands, read when the window opens. */
export interface SessionState {
  connecting: string | null;
  connected: ConnectedInfo | null;
  pinRequest: PinRequest | null;
}

export interface SessionFailure {
  address: string;
  error: CommandError;
}
