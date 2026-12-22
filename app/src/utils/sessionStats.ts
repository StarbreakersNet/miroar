import type { AudioStats, EncoderInfo, HostStats, StreamStats } from "@/types/Session";
import type { VideoFormat } from "@/types/Video";

export type StatsKey =
  | "hostFps"
  | "fps"
  | "clientFps"
  | "shownFps"
  | "encode"
  | "send"
  | "bitrate"
  | "totalLatency"
  | "latency"
  | "transfer"
  | "decode"
  | "display"
  | "rtt"
  | "qp"
  | "lost"
  | "dropped"
  | "delivery"
  | "audio"
  | "audioGlitches"
  | "audioGaps";

export interface StatsRow {
  key: StatsKey;
  value: string | null;
}

function milliseconds(value: number | null) {
  return value === null ? null : `${value.toFixed(1)} ms`;
}

function hostFps(host: HostStats | null) {
  if (host === null) {
    return null;
  }
  const screen = host.screenFps === null ? "—" : host.screenFps.toFixed(0);
  return `${screen} / ${host.encodedFps}`;
}

function shownFps({ presentedFps, displayHz }: StreamStats) {
  if (presentedFps === null) {
    return null;
  }
  const display = displayHz === null ? "" : ` (${displayHz} Hz)`;
  return `${presentedFps.toFixed(0)}${display}`;
}

function clientFps(stats: StreamStats) {
  const shown = shownFps(stats);
  return stats.decodedFps === null || shown === null
    ? null
    : `${stats.decodedFps.toFixed(0)} / ${shown}`;
}

function encodeTime(host: HostStats | null) {
  if (host === null) {
    return null;
  }
  return `${(host.encodeUs / 1000).toFixed(1)} ms (max ${(host.encodeUsMax / 1000).toFixed(1)})`;
}

function encoderQp(host: HostStats | null) {
  if (host === null || host.qpAverage === null || host.qpMax === null) {
    return null;
  }
  return `${host.qpAverage} (max ${host.qpMax})`;
}

function audioBuffer(audio: AudioStats | null) {
  if (audio === null) {
    return null;
  }
  const sign = audio.driftPpm >= 0 ? "+" : "";
  const output = audio.outputMs === null ? "" : ` + ${audio.outputMs.toFixed(0)}`;
  return `${audio.bufferMs.toFixed(0)}${output} ms · ${sign}${audio.driftPpm.toFixed(0)} ppm`;
}

function audioGlitches(audio: AudioStats | null) {
  return audio === null ? null : `${audio.underruns} / ${audio.overflows} / ${audio.packetsLost}`;
}

function audioGaps(audio: AudioStats | null) {
  if (audio === null || audio.arrivalGapMs === null || audio.renderGapMs === null) {
    return null;
  }
  return `${audio.arrivalGapMs.toFixed(0)} / ${audio.renderGapMs.toFixed(0)} ms`;
}

export function statsRows(stats: StreamStats): StatsRow[] {
  const { host } = stats;
  return [
    { key: "hostFps", value: hostFps(host) },
    { key: "fps", value: stats.fps.toFixed(0) },
    { key: "clientFps", value: clientFps(stats) },
    { key: "encode", value: encodeTime(host) },
    { key: "send", value: host === null ? null : milliseconds(host.sendUs / 1000) },
    { key: "bitrate", value: `${stats.bitrateMbps.toFixed(0)} Mbit/s` },
    { key: "totalLatency", value: milliseconds(stats.totalLatencyMs) },
    { key: "latency", value: milliseconds(stats.networkLatencyMs) },
    { key: "transfer", value: milliseconds(stats.transferMs) },
    { key: "decode", value: milliseconds(stats.decodeMs) },
    { key: "display", value: milliseconds(stats.displayMs) },
    { key: "rtt", value: milliseconds(stats.rttMs) },
    { key: "qp", value: encoderQp(host) },
    { key: "lost", value: `${stats.framesLost} / ${stats.framesRecovered}` },
    { key: "audio", value: audioBuffer(stats.audio) },
    { key: "audioGlitches", value: audioGlitches(stats.audio) },
    { key: "audioGaps", value: audioGaps(stats.audio) },
  ];
}

/** A capture box is read on the client: neither host nor network */
export function captureStatsRows(stats: StreamStats): StatsRow[] {
  return [
    { key: "fps", value: stats.fps.toFixed(0) },
    { key: "shownFps", value: shownFps(stats) },
    { key: "delivery", value: milliseconds(stats.networkLatencyMs) },
    { key: "display", value: milliseconds(stats.displayMs) },
    { key: "dropped", value: String(stats.framesLost) },
    { key: "audio", value: audioBuffer(stats.audio) },
    { key: "audioGlitches", value: audioGlitches(stats.audio) },
    { key: "audioGaps", value: audioGaps(stats.audio) },
  ];
}

/** What the host knows about its own stream, shown in host mode */
export function hostStatsRows(host: HostStats): StatsRow[] {
  return [
    { key: "hostFps", value: hostFps(host) },
    { key: "encode", value: encodeTime(host) },
    { key: "send", value: milliseconds(host.sendUs / 1000) },
    { key: "qp", value: encoderQp(host) },
  ];
}

export function formatSummary(format: VideoFormat) {
  const chroma = format.chroma === "yuv444" ? "4:4:4" : "4:2:0";
  const { width, height } = format.resolution;
  const signal = format.hdr ? " HDR10" : "";
  return `${width} × ${height} · ${format.fps} i/s · ${chroma} ${format.bitDepth} bits${signal}`;
}

const ENCODER_NAMES: Record<EncoderInfo["kind"], string> = {
  nvenc: "NVENC",
  amf: "AMF",
  qsv: "Quick Sync",
  testPattern: "—",
};

/** AMD and Intel encoders are written without the hardware to test them. */
export function isExperimental(encoder: EncoderInfo) {
  return encoder.kind === "amf" || encoder.kind === "qsv";
}

export function formatEncoder(encoder: EncoderInfo) {
  const name = ENCODER_NAMES[encoder.kind];
  return encoder.gpu === "" ? name : `${name} · ${encoder.gpu}`;
}
