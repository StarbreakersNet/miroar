import { describe, expect, it } from "vitest";
import { pictureBox, windowBox } from "@/utils/windowLayout";
import type { WindowOptions } from "@/types/Video";

const SCREEN = { width: 3840, height: 2160 };
const ULTRAWIDE = { width: 3840, height: 1080 };
const FULL = { x: 0, y: 0, width: 1, height: 1 };

function options(values: Partial<WindowOptions>) {
  return { mode: "borderless", placement: "center", scaling: "fit", ...values } as WindowOptions;
}

describe("windowBox", () => {
  it("covers the screen in full screen", () => {
    expect(windowBox(options({ mode: "fullscreen" }), ULTRAWIDE, SCREEN)).toEqual(FULL);
  });

  it("puts an ultrawide stream exactly on half of a 16:9 screen", () => {
    const box = windowBox(options({ placement: "bottomHalf" }), ULTRAWIDE, SCREEN);
    expect(box).toEqual({ x: 0, y: 0.5, width: 1, height: 0.5 });
  });

  it("takes the whole half when the picture covers the window", () => {
    const box = windowBox(options({ placement: "topHalf", scaling: "fill" }), SCREEN, SCREEN);
    expect(box).toEqual({ x: 0, y: 0, width: 1, height: 0.5 });
  });

  it("keeps the stream's proportions on a half otherwise", () => {
    const box = windowBox(options({ placement: "topHalf" }), SCREEN, SCREEN);
    expect(box).toEqual({ x: 0.25, y: 0, width: 0.5, height: 0.5 });
  });
});

describe("pictureBox", () => {
  const half = { x: 0, y: 0, width: 1, height: 0.5 };

  it("leaves bars on the sides when the picture is narrower than the window", () => {
    const box = pictureBox(options({}), half, SCREEN, SCREEN);
    expect(box).toEqual({ x: 0.25, y: 0, width: 0.5, height: 1 });
  });

  it("overflows when the picture fills the window", () => {
    const box = pictureBox(options({ scaling: "fill" }), half, SCREEN, SCREEN);
    expect(box).toEqual({ x: 0, y: -0.5, width: 1, height: 2 });
  });

  it("only uses whole multiples with integer scaling", () => {
    const stream = { width: 1600, height: 900 };
    const box = pictureBox(options({ scaling: "integer" }), FULL, stream, SCREEN);
    expect(box.width).toBeCloseTo(3200 / 3840);
  });
});
