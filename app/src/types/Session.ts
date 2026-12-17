import type { VideoFormat } from "@/types/Video";

export interface StreamStats {
  fps: number;
  bitrateMbps: number;
  framesLost: number;
  framesRecovered: number;
  networkLatencyMs: number | null;
  decodeMs: number | null;
  rttMs: number | null;
  encoderQp: number | null;
  encoderQpMax: number | null;
  audio: AudioStats | null;
}

export interface AudioStats {
  bufferMs: number;
  targetMs: number;
  driftPpm: number;
  underruns: number;
  overflows: number;
  packetsLost: number;
}

export type EndReason =
  | { reason: "stopped" }
  | { reason: "serverClosed" }
  | { reason: "serverError"; kind: string }
  | { reason: "windowClosed" }
  | { reason: "networkError"; detail: string };

export type SessionEvent =
  { type: "stats"; stats: StreamStats } | { type: "ended"; end: EndReason };

export interface ConnectedInfo {
  address: string;
  serverName: string;
  format: VideoFormat;
  hasAudio: boolean;
}

export interface PinRequest {
  address: string;
  hostName: string;
}
