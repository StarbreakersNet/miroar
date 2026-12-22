import { describe, expect, it } from "vitest";
import { captureLatencySteps, latencySteps } from "@/utils/latency";
import type { StreamStats } from "@/types/Session";

function stats(values: Partial<StreamStats>) {
  return { networkLatencyMs: 7, decodeMs: 3, displayMs: 8, ...values } as StreamStats;
}

function host(encodeUs: number) {
  return { encodeUs } as StreamStats["host"];
}

describe("latencySteps", () => {
  it("takes the encoding out of the time until the frame is received", () => {
    expect(latencySteps(stats({ host: host(4500) }))).toEqual([
      { key: "encode", ms: 4.5 },
      { key: "network", ms: 2.5 },
      { key: "decode", ms: 3 },
      { key: "display", ms: 8 },
    ]);
  });

  it("never gives a negative network time", () => {
    expect(latencySteps(stats({ host: host(9000) }))[1]).toEqual({ key: "network", ms: 0 });
  });

  it("keeps a single step until the host has sent its own measures", () => {
    expect(latencySteps(stats({ host: null })).map(step => step.key)).toEqual([
      "received",
      "decode",
      "display",
    ]);
  });

  it("is empty while a part is unknown", () => {
    expect(latencySteps(stats({ displayMs: null }))).toEqual([]);
  });
});

describe("captureLatencySteps", () => {
  it("goes from the box to the screen, with neither network nor decoding", () => {
    expect(captureLatencySteps(stats({ decodeMs: null }))).toEqual([
      { key: "delivery", ms: 7 },
      { key: "display", ms: 8 },
    ]);
  });

  it("is empty until a frame is shown", () => {
    expect(captureLatencySteps(stats({ displayMs: null }))).toEqual([]);
  });
});
