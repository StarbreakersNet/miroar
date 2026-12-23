import { describe, expect, it } from "vitest";
import {
  formatEncoder,
  formatSummary,
  hostStatsRows,
  isExperimental,
  statsRows,
} from "@/utils/sessionStats";

describe("statsRows", () => {
  it("formats the values and leaves missing ones empty", () => {
    const rows = statsRows({
      fps: 164.6,
      decodedFps: 164.6,
      presentedFps: 163.2,
      displayHz: 165,
      bitrateMbps: 498.4,
      framesLost: 2,
      framesRecovered: 15,
      networkLatencyMs: 1.26,
      transferMs: 0.48,
      totalLatencyMs: 15.24,
      displayMs: 6.31,
      isDisplayUncertain: false,
      unevennessMs: null,
      decodeMs: null,
      rttMs: 0.4,
      host: {
        screenFps: 165,
        encodedFps: 165,
        encodeUs: 3140,
        encodeUsMax: 5020,
        sendUs: 880,
        qpAverage: 14,
        qpMax: 21,
        hasGpuPriority: true,
      },
      audio: {
        bufferMs: 25.4,
        targetMs: 25.7,
        driftPpm: -42.4,
        underruns: 1,
        overflows: 0,
        packetsLost: 3,
        outputMs: 9.2,
        arrivalGapMs: 15.6,
        renderGapMs: 10.7,
      },
    });
    expect(rows).toEqual([
      { key: "hostFps", value: "165 / 165" },
      { key: "fps", value: "165" },
      { key: "clientFps", value: "165 / 163 (165 Hz)" },
      { key: "encode", value: "3.1 ms (max 5.0)" },
      { key: "send", value: "0.9 ms" },
      { key: "bitrate", value: "498 Mbit/s" },
      { key: "totalLatency", value: "15.2 ms" },
      { key: "latency", value: "1.3 ms" },
      { key: "transfer", value: "0.5 ms" },
      { key: "decode", value: null },
      { key: "display", value: "6.3 ms" },
      { key: "rtt", value: "0.4 ms" },
      { key: "qp", value: "14 (max 21)" },
      { key: "lost", value: "2 / 15" },
      { key: "audio", value: "25 + 9 ms · -42 ppm" },
      { key: "audioGlitches", value: "1 / 0 / 3" },
      { key: "audioGaps", value: "16 / 11 ms" },
    ]);
  });

  it("leaves the audio rows empty without audio", () => {
    const rows = statsRows({
      fps: 60,
      decodedFps: null,
      presentedFps: null,
      displayHz: null,
      bitrateMbps: 10,
      framesLost: 0,
      framesRecovered: 0,
      networkLatencyMs: null,
      transferMs: null,
      totalLatencyMs: null,
      displayMs: null,
      isDisplayUncertain: false,
      unevennessMs: null,
      decodeMs: null,
      rttMs: null,
      host: null,
      audio: null,
    });
    expect(rows.slice(-3)).toEqual([
      { key: "audio", value: null },
      { key: "audioGlitches", value: null },
      { key: "audioGaps", value: null },
    ]);
  });
});

describe("formatSummary", () => {
  it("summarizes the negotiated format", () => {
    expect(
      formatSummary({
        resolution: { width: 3840, height: 1080 },
        fps: 165,
        codec: "hevc",
        chroma: "yuv444",
        bitDepth: "10",
        hdr: false,
        bitrateKbps: 500000,
      })
    ).toBe("3840 × 1080 · 165 i/s · 4:4:4 10 bits");
  });
});

describe("hostStatsRows", () => {
  it("keeps what the host measures itself", () => {
    const rows = hostStatsRows({
      screenFps: null,
      encodedFps: 120,
      encodeUs: 3140,
      encodeUsMax: 5020,
      sendUs: 880,
      qpAverage: null,
      qpMax: null,
      hasGpuPriority: false,
    });
    expect(rows).toEqual([
      { key: "hostFps", value: "— / 120" },
      { key: "encode", value: "3.1 ms (max 5.0)" },
      { key: "send", value: "0.9 ms" },
      { key: "qp", value: null },
    ]);
  });
});

describe("formatEncoder", () => {
  it("names the encoder and the host's GPU, and flags AMD and Intel as experimental", () => {
    const nvenc = { kind: "nvenc" as const, gpu: "NVIDIA GeForce RTX 4080" };
    const amf = { kind: "amf" as const, gpu: "AMD Radeon RX 7800 XT" };
    expect(formatEncoder(nvenc)).toBe("NVENC · NVIDIA GeForce RTX 4080");
    expect(formatEncoder({ kind: "testPattern", gpu: "" })).toBe("—");
    expect(isExperimental(nvenc)).toBe(false);
    expect(isExperimental(amf)).toBe(true);
    expect(isExperimental({ kind: "qsv", gpu: "Intel(R) Arc(TM) A770" })).toBe(true);
  });
});
