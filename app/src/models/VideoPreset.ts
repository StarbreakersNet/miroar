import type { Resolution } from "@/types/Video";

export const RESOLUTION_PRESETS: Resolution[] = [
  { width: 3840, height: 2160 },
  { width: 3840, height: 1080 },
  { width: 3440, height: 1440 },
  { width: 2560, height: 1440 },
  { width: 1920, height: 1080 },
];

export const FPS_PRESETS = [60, 120, 144, 165];

export const BITRATE_MIN_MBPS = 20;
export const BITRATE_MAX_MBPS = 1000;

export const HDR_PEAK_MIN_NITS = 100;
export const HDR_PEAK_MAX_NITS = 10000;

export const READY_PAUSE_MAX_SECONDS = 10;
