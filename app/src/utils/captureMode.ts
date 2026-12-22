import type { CaptureMode } from "@/types/Capture";

export function captureModeKey({ resolution, fps, isCompressed }: CaptureMode) {
  return `${resolution.width}x${resolution.height}@${fps}${isCompressed ? "c" : ""}`;
}

export function captureSize({ resolution }: CaptureMode) {
  return `${resolution.width} × ${resolution.height}`;
}
