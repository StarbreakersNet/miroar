import { describe, expect, it } from "vitest";
import { captureModeKey } from "@/utils/captureMode";

describe("captureModeKey", () => {
  const mode = { resolution: { width: 1920, height: 1080 }, fps: 60, isCompressed: false };

  it("tells two modes of the same size apart", () => {
    const keys = [
      mode,
      { ...mode, fps: 120 },
      { ...mode, isCompressed: true },
      { ...mode, resolution: { width: 1280, height: 720 } },
    ].map(captureModeKey);
    expect(new Set(keys).size).toBe(4);
  });
});
