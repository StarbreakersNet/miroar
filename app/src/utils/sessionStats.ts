import type { StreamStats } from "@/types/Session";
import type { VideoFormat } from "@/types/Video";

export type StatsKey = "fps" | "bitrate" | "latency" | "decode" | "rtt" | "qp" | "lost";

export interface StatsRow {
  key: StatsKey;
  value: string | null;
}

function milliseconds(value: number | null) {
  return value === null ? null : `${value.toFixed(1)} ms`;
}

export function statsRows(stats: StreamStats): StatsRow[] {
  return [
    { key: "fps", value: stats.fps.toFixed(0) },
    { key: "bitrate", value: `${stats.bitrateMbps.toFixed(0)} Mbit/s` },
    { key: "latency", value: milliseconds(stats.networkLatencyMs) },
    { key: "decode", value: milliseconds(stats.decodeMs) },
    { key: "rtt", value: milliseconds(stats.rttMs) },
    {
      key: "qp",
      value:
        stats.encoderQp === null || stats.encoderQpMax === null
          ? null
          : `${stats.encoderQp} (max ${stats.encoderQpMax})`,
    },
    { key: "lost", value: `${stats.framesLost} / ${stats.framesRecovered}` },
  ];
}

export function formatSummary(format: VideoFormat) {
  const chroma = format.chroma === "yuv444" ? "4:4:4" : "4:2:0";
  const { width, height } = format.resolution;
  const signal = format.hdr ? " HDR10" : "";
  return `${width} × ${height} · ${format.fps} i/s · ${chroma} ${format.bitDepth} bits${signal}`;
}
