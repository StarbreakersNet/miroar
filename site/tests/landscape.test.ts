import { describe, expect, it } from "vitest";
import { paletteAt } from "@/utils/landscape/palette";
import { DelayedReflection } from "@/utils/landscape/reflection";
import { landscapeAt, STEP_COUNT } from "@/utils/landscape/timeline";

const VIEWPORT = { width: 1440, height: 900, canvasHeight: 900 };
const MARKS = { rise: 1080, lake: 4860, dawn: 6750 };

function at(scroll: number) {
  return landscapeAt(scroll, MARKS, VIEWPORT);
}

describe("landscape", () => {
  it("starts at night, the sun half set in its frame", () => {
    const start = at(0);
    expect(start).toMatchObject({ day: 0, steps: 0, sunY: 0, frameAlpha: 1, boatAlpha: 0 });
    expect(start.night).toBe(1);
  });

  it("goes through every step before the picture shows", () => {
    const pinnedEnd = MARKS.lake - VIEWPORT.height;
    expect(at(MARKS.rise).steps).toBe(0);
    expect(at(pinnedEnd)).toMatchObject({ steps: STEP_COUNT, pictureAlpha: 1 });
  });

  it("shows the boat on the lake, then daylight without it", () => {
    expect(at(MARKS.lake)).toMatchObject({ boatAlpha: 1, pictureAlpha: 0, frameAlpha: 0 });
    expect(at(MARKS.dawn)).toMatchObject({ boatAlpha: 0, day: 1, palette: paletteAt(1) });
  });
});

describe("pinned texts", () => {
  it("leave before the page carries them over the sun", () => {
    const { rise, lake, dawn } = MARKS;
    expect(at((rise + lake) / 2)).toMatchObject({ stepsOpacity: 1, sliderOpacity: 1 });
    expect(at(lake - VIEWPORT.height * 0.7).stepsOpacity).toBe(0);
    expect(at(lake).sliderOpacity).toBe(1);
    expect(at(dawn - VIEWPORT.height * 0.7).sliderOpacity).toBe(0);
  });

  it("leaves the dawn clear, then lays the mist under the texts", () => {
    expect(at(MARKS.dawn - VIEWPORT.height * 0.2).mist).toBe(0);
    expect(at(MARKS.dawn + VIEWPORT.height * 0.4).mist).toBe(1);
  });
});

describe("reflection", () => {
  it("shows where the boat was", () => {
    const reflection = new DelayedReflection();
    [0, 100, 200, 300].forEach(time => reflection.record(time, time / 100));
    expect(reflection.positionAt(300, 200)).toBe(1);
    expect(reflection.positionAt(300, 0)).toBe(3);
  });

  it("starts from the first position known", () => {
    const reflection = new DelayedReflection();
    reflection.record(500, 0.4);
    expect(reflection.positionAt(500, 400)).toBe(0.4);
  });
});
