import { describe, expect, it } from "vitest";
import {
  aspectRatio,
  bitrateLabel,
  pixelRate,
  rawBitrateMbps,
  resolutionLabel,
  streamedResolution,
} from "@/utils/videoFormat";
import type { VideoFormat } from "@/types/Video";

const FORMAT: VideoFormat = {
  resolution: { width: 0, height: 0 },
  fps: 100,
  codec: "hevc",
  chroma: "yuv444",
  bitDepth: "10",
  hdr: false,
  bitrateKbps: 500000,
};

describe("videoFormat", () => {
  it("gives the reduced width/height ratio", () => {
    expect(aspectRatio({ width: 3840, height: 2160 })).toBe("16:9");
    expect(aspectRatio({ width: 3840, height: 1080 })).toBe("32:9");
  });

  it("calls displays sold as 21:9 that way", () => {
    expect(aspectRatio({ width: 2560, height: 1080 })).toBe("21:9");
    expect(aspectRatio({ width: 3440, height: 1440 })).toBe("21:9");
  });

  it("writes a readable resolution", () => {
    expect(resolutionLabel({ width: 3840, height: 1080 })).toBe("3840 × 1080 (32:9)");
  });

  it("computes the pixel rate", () => {
    expect(pixelRate({ width: 3840, height: 1080 }, 165)).toBe(684288000);
  });

  it("writes the bitrate in Mbit/s above 1000 kbit/s", () => {
    expect(bitrateLabel(500000)).toBe("500 Mbit/s");
    expect(bitrateLabel(800)).toBe("800 kbit/s");
  });

  it("keeps the display's size when none is asked for", () => {
    const display = { width: 3840, height: 1080 };
    expect(streamedResolution(display, { width: 0, height: 0 })).toEqual(display);
  });

  it("reduces a larger display, keeping its proportions", () => {
    expect(
      streamedResolution({ width: 3840, height: 1080 }, { width: 1920, height: 1080 })
    ).toEqual({ width: 1920, height: 540 });
  });

  it("never enlarges a smaller display", () => {
    const display = { width: 1920, height: 1080 };
    expect(streamedResolution(display, { width: 3840, height: 2160 })).toEqual(display);
  });

  it("weighs the picture before compression", () => {
    const resolution = { width: 1000, height: 1000 };
    expect(rawBitrateMbps(resolution, FORMAT)).toBe(3000);
    expect(rawBitrateMbps(resolution, { ...FORMAT, chroma: "yuv420", bitDepth: "8" })).toBe(1200);
  });
});
