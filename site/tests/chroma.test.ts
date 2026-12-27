import { describe, expect, it } from "vitest";
import { halveChroma } from "@/utils/chroma";

function picture(pixels: number[][], width: number) {
  return {
    data: new Uint8ClampedArray(pixels.flatMap(pixel => [...pixel, 255])),
    width,
    height: pixels.length / width,
  } as ImageData;
}

describe("halveChroma", () => {
  it("leaves a plain color alone", () => {
    const red = [200, 40, 60];
    const result = halveChroma(picture([red, red, red, red], 2));
    expect([...result.slice(0, 3)]).toEqual(red);
  });

  it("mixes the colors of neighboring pixels", () => {
    const result = halveChroma(
      picture(
        [
          [255, 0, 0],
          [0, 0, 255],
          [255, 0, 0],
          [0, 0, 255],
        ],
        2
      )
    );
    expect(result[2]).toBeGreaterThan(60);
  });
});
