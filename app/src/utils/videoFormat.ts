import type { Resolution } from "@/types/Video";

function greatestCommonDivisor(a: number, b: number): number {
  return b === 0 ? a : greatestCommonDivisor(b, a % b);
}

export function aspectRatio({ width, height }: Resolution) {
  const divisor = greatestCommonDivisor(width, height);
  // Les écrans vendus "21:9" n'en sont pas exactement : 2560 × 1080 (64:27), 3440 × 1440 (43:18)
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
