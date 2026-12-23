import type { CommandError } from "@/types/App";
import type { HostUpdate } from "@/types/Update";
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
  transferMs: number | null;
  decodeMs: number | null;
  displayMs: number | null;
  /** The system's times may not be the screen's */
  isDisplayUncertain: boolean;
  /** How far the time between two frames is from what it was on the host */
  unevennessMs: number | null;
  totalLatencyMs: number | null;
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
  | { reason: "networkError"; detail: string }
  | { reason: "hostUpdating" };

export type SessionEvent =
  { type: "stats"; stats: StreamStats } | { type: "ended"; end: EndReason };

export type EncoderKind = "nvenc" | "amf" | "qsv" | "testPattern";

export interface EncoderInfo {
  kind: EncoderKind;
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

/** A host restarting after the update this client asked for: it is watched again once back. */
export interface Reconnecting {
  address: string;
  hostName: string;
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
  /** Absent for a host that cannot update from the client. */
  hostUpdate?: HostUpdate | null;
  reconnecting?: Reconnecting | null;
}

export interface SessionFailure {
  address: string;
  error: CommandError;
  // The stream window shows it until the user closes it
  isShownInWindow: boolean;
}

export interface StreamTexts {
  title: string;
  ready: string;
  failed: string;
  steps: [string, string, string, string];
  cancel: string;
  close: string;
  retry: string;
  errors: Record<string, string>;
  menu: StreamMenuTexts;
  stats: StreamStatsTexts;
}

export interface StreamMenuTexts {
  moveHint: string;
  close: string;
  minimize: string;
  fullscreen: string;
  stats: string;
  mute: string;
  unmute: string;
  volume: string;
  reconnect: string;
  stop: string;
  more: string;
  display: string;
  windowed: string;
  borderless: string;
  alwaysOnTop: string;
  resetPosition: string;
  detailedStats: string;
  settings: string;
  presentTiming: string;
  presentSynced: string;
  presentImmediate: string;
  presentWithWindow: string;
  crop: string;
  uncrop: string;
  autoCrop: string;
  hideDesktop: string;
  showDesktop: string;
  hideDesktopNeedsUpdate: string;
  noHostWindow: string;
  takeControl: string;
  takeControlLong: string;
  /** `{code}`: the command's exit code */
  actionFailed: string;
  actionTimedOut: string;
  actionNotStarted: string;
  /** Good, fair, poor */
  quality: [string, string, string];
}

export interface StreamStatsTexts {
  decimalSeparator: string;
  fps: string;
  host: string;
  link: string;
  client: string;
  sound: string;
  frames: string;
  bitrate: string;
  latency: string;
  transfer: string;
  roundTrip: string;
  losses: string;
  repaired: string;
  screen: string;
  encoded: string;
  encoding: string;
  sending: string;
  gpu: string;
  gpuNormal: string;
  received: string;
  decoded: string;
  shown: string;
  decoding: string;
  displaying: string;
  uncertain: string;
  evenness: string;
  buffer: string;
  drift: string;
  underruns: string;
  overflows: string;
  longestGap: string;
  max: string;
  output: string;
  render: string;
  peak: string;
  hostHdr: string;
  hostSdr: string;
  /** `{size}`: what the window shows of the picture */
  cropped: string;
}
