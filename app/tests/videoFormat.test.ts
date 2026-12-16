import { describe, expect, it } from "vitest";
import { aspectRatio, bitrateLabel, pixelRate, resolutionLabel } from "@/utils/videoFormat";

describe("videoFormat", () => {
  it("donne le rapport largeur/hauteur réduit", () => {
    expect(aspectRatio({ width: 3840, height: 2160 })).toBe("16:9");
    expect(aspectRatio({ width: 3840, height: 1080 })).toBe("32:9");
  });

  it("appelle 21:9 les écrans vendus comme tels", () => {
    expect(aspectRatio({ width: 2560, height: 1080 })).toBe("21:9");
    expect(aspectRatio({ width: 3440, height: 1440 })).toBe("21:9");
  });

  it("écrit une définition lisible", () => {
    expect(resolutionLabel({ width: 3840, height: 1080 })).toBe("3840 × 1080 (32:9)");
  });

  it("calcule le nombre de pixels par seconde", () => {
    expect(pixelRate({ width: 3840, height: 1080 }, 165)).toBe(684288000);
  });

  it("écrit le débit en Mbit/s au-delà de 1000 kbit/s", () => {
    expect(bitrateLabel(500000)).toBe("500 Mbit/s");
    expect(bitrateLabel(800)).toBe("800 kbit/s");
  });
});
