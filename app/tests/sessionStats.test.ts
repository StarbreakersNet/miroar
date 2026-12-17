import { describe, expect, it } from "vitest";
import { formatSummary, statsRows } from "@/utils/sessionStats";

describe("statsRows", () => {
  it("formate les valeurs et laisse vides celles qui manquent", () => {
    const rows = statsRows({
      fps: 164.6,
      bitrateMbps: 498.4,
      framesLost: 2,
      framesRecovered: 15,
      networkLatencyMs: 1.26,
      decodeMs: null,
      rttMs: 0.4,
      encoderQp: 14,
      encoderQpMax: 21,
    });
    expect(rows).toEqual([
      { key: "fps", value: "165" },
      { key: "bitrate", value: "498 Mbit/s" },
      { key: "latency", value: "1.3 ms" },
      { key: "decode", value: null },
      { key: "rtt", value: "0.4 ms" },
      { key: "qp", value: "14 (max 21)" },
      { key: "lost", value: "2 / 15" },
    ]);
  });
});

describe("formatSummary", () => {
  it("résume le format négocié", () => {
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
