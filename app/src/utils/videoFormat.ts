import type { Resolution, VideoFormat } from "@/types/Video";

function greatestCommonDivisor(a: number, b: number): number {
  return b === 0 ? a : greatestCommonDivisor(b, a % b);
}

export function aspectRatio({ width, height }: Resolution) {
  const divisor = greatestCommonDivisor(width, height);
  // Displays sold as "21:9" are not exactly that: 2560 × 1080 (64:27), 3440 × 1440 (43:18)
  return Math.abs(width / height - 21 / 9) < 0.06
    ? "21:9"
    : `${width / divisor}:${height / divisor}`;
}

export function resolutionLabel(resolution: Resolution) {
  return `${resolution.width} × ${resolution.height} (${aspectRatio(resolution)})`;
}

export function pixelRate(resolution: Resolution, fps: number) {
  return resolution.width * resolution.height * fps;
}

export function bitrateLabel(kbps: number) {
  return kbps >= 1000 ? `${Math.round(kbps / 1000)} Mbit/s` : `${kbps} kbit/s`;
}

/** The host's display once reduced to the largest size asked for; 0 × 0 asks for its own */
export function streamedResolution(display: Resolution, asked: Resolution): Resolution {
  const isNative = asked.width === 0 || asked.height === 0;
  const zoom = isNative
    ? 1
    : Math.min(1, asked.width / display.width, asked.height / display.height);
  return { width: Math.round(display.width * zoom), height: Math.round(display.height * zoom) };
}

/** What the picture weighs before the host compresses it, in Mbit/s */
export function rawBitrateMbps(resolution: Resolution, format: VideoFormat) {
  // 4:2:0 keeps one color sample out of four
  const samples = format.chroma === "yuv444" ? 3 : 1.5;
  return (pixelRate(resolution, format.fps) * samples * Number(format.bitDepth)) / 1_000_000;
}
