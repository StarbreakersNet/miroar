import { describe, expect, it } from "vitest";
import { aspectRatio, bitrateLabel, pixelRate, resolutionLabel } from "@/utils/videoFormat";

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
});
