import type { ActionSettings } from "@/types/Action";

export interface Resolution {
  width: number;
  height: number;
}

export type ChromaSampling = "yuv420" | "yuv444";

export type BitDepth = "8" | "10";

export interface VideoFormat {
  resolution: Resolution;
  fps: number;
  codec: "hevc";
  chroma: ChromaSampling;
  bitDepth: BitDepth;
  hdr: boolean;
  bitrateKbps: number;
}

export interface DecoderCapabilities {
  maxResolution: Resolution;
  maxFps: number;
  maxPixelRate: number;
  maxChroma: ChromaSampling;
  maxBitDepth: BitDepth;
  hdr: boolean;
}

export type WindowMode = "windowed" | "borderless" | "fullscreen";

export type WindowPlacement = "center" | "topHalf" | "bottomHalf" | "remembered";

export type Scaling = "fit" | "fill" | "stretch" | "integer" | "native";

/** When the window's frames leave for the screen, outside fullscreen */
export type PresentTiming = "synced" | "immediate" | "withWindow";

/** How the host cuts its windows out while its desktop is hidden; times in microseconds */
export interface DesktopTuning {
  edgeTrim: number;
  cornerRadius: number;
  panelTrim: number;
  panelRadius: number;
  motionMarginUs: number;
  motionShiftUs: number;
}

export interface WindowOptions {
  mode: WindowMode;
  placement: WindowPlacement;
  showStats: boolean;
  showDetailedStats: boolean;
  hdrPeakNits: number;
  scaling: Scaling;
  isAlwaysOnTop: boolean;
  /** 0 to 100 */
  volume: number;
  isMuted: boolean;
  hasAutoCrop: boolean;
  hidesDesktop: boolean;
  desktopTuning: DesktopTuning;
  /** Only chosen in the stream window's menu */
  presentTiming: PresentTiming;
  hasOutline: boolean;
  /** How long the connection progress stays once all its steps are done */
  readyPauseMs: number;
}

export interface StreamSettings {
  format: VideoFormat;
  window: WindowOptions;
  audio: boolean;
  parityPercent: number;
  /** `null`: the system's choice */
  networkInterface: string | null;
  actions: ActionSettings;
}
